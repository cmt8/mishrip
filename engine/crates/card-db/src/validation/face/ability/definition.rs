//! Requirements specific to each kind of ability.

use super::{AbilityCheck, Origin, Slot, SpellLinks};
use crate::rules::Rules;
use crate::validation::body::{BodySource, authored_parts, check_body};
use crate::validation::costs::{
    check_activation_cost, check_cost, check_cost_parts, check_waterbend, devotion_cost,
    mana_countable, mana_counter_cost, mana_counter_limit, mana_counter_x, mana_creature_exile,
    mana_discard_cost, mana_filter, mana_forage, mana_from_sacrificed_counters,
    mana_graveyard_exile, mana_haste_filter, mana_life_cost, mana_sacrifice_value,
    mana_sacrificed_land, mana_side_effect, mana_tap_cost, mana_tap_tokens, tap_alternative,
    tap_exert_cost,
};
use crate::validation::face::{CastingCosts, FaceFacts, Grants, looks_at_top};
use crate::validation::links::{coin_hand_price, counter_shield, gives_top_exile};
use crate::validation::targets::{cast_history_filter, selector};
use card_model as cm;
use card_model::{
    AbilityDef, ActivationZone, Amount, Body, CardType, Condition, Cost, Effect, Layout, Mode,
    ObjRef, PlayerRef, ReplaceWith, Replaces, TargetFilter, TargetRef, Trigger, Who,
};

/// CR 603.2h, 707.9b, 707.10f. One optional copy of a
/// permanent spell on the stack. The exception is copiable.
fn once_nonlegendary_copy(when: &Trigger, body: &Body) -> bool {
    let Trigger::UntilActionTaken(event) = when else {
        return false;
    };
    let Trigger::Cast {
        by: Who::You,
        types,
        spells,
        nth: None,
        copies: false,
    } = event.as_ref()
    else {
        return false;
    };
    let Body::Effect(Mode {
        targets,
        groups,
        effect: Effect::May(action),
    }) = body
    else {
        return false;
    };
    !types.is_empty()
        && types.iter().all(|ty| {
            matches!(
                ty,
                CardType::Artifact
                    | CardType::Battle
                    | CardType::Creature
                    | CardType::Enchantment
                    | CardType::Planeswalker
            )
        })
        && spells.is_empty()
        && targets.is_empty()
        && groups.is_empty()
        && matches!(action.as_ref(), Effect::CopySpell {
            what: ObjRef::Triggering,
            count: Amount::Fixed(1),
            new_targets: false,
            except,
            copier: None,
            uncopyable: false,
            haste_and_sacrifice: None,
        } if except == &[cm::CopyExcept::NotLegendary])
}

fn player_counter(kind: cm::CounterKind) -> bool {
    matches!(
        kind,
        cm::CounterKind::POISON
            | cm::CounterKind::EXPERIENCE
            | cm::CounterKind::ENERGY
            | cm::CounterKind::RAD
    )
}

impl AbilityCheck<'_> {
    pub(super) fn check_definition(
        &self,
        origin: &Origin,
        spells: &SpellLinks<'_>,
        p: &mut Vec<String>,
    ) {
        let i = self.slot.index();
        let granted = matches!(self.slot, Slot::Granted(_));
        let a = self.definition;
        // CR 603.2h, 707.10. The copy instruction reads the spell
        // from the cast event and consumes the action only if chosen.
        let rules = &self.rules;
        if rules.has(|item| {
            matches!(
                item,
                cm::Effect::LibraryCast(cm::LibraryCast::InstantOrSorceryByPower { .. })
            )
        }) && (granted
            || !matches!(a,AbilityDef::Triggered {
                when: Trigger::Attacks(cm::ObjFilter::This),
                body: Body::Effect(Mode { effect: Effect::LibraryCast(cm::LibraryCast::InstantOrSorceryByPower {..}),targets,groups }),
                ..
            } if targets.is_empty() && groups.is_empty()))
        {
            p.push(
                self.slot.at(
                    "a private power-limited cast needs the source's own attack trigger".into(),
                ),
            );
        }
        if rules.has(|cost: &Cost| cost.historic_minimum().is_some())
            && (granted
                || !matches!(a, AbilityDef::Activated { from: ActivationZone::Battlefield, cost, .. }
                if cost.historic_minimum().is_some()))
        {
            p.push(
                self.slot
                    .at("historic exile must be a battlefield activation cost".into()),
            );
        }
        if rules.has(|cost: &Cost| cost.evidence().is_some())
            && !matches!(
                a,
                AbilityDef::OptionalCost {
                    kind: cm::OptionalCostKind::CollectEvidence,
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("collect evidence must be the spell's optional cost".into()),
            );
        }
        let haste_copy = matches!(a, AbilityDef::Triggered {
            when: Trigger::UntilActionTaken(event),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode { targets, groups, effect: Effect::May(copy) })
        } if targets.is_empty() && groups.is_empty() && **copy == Effect::CopySpellWithHaste
            && matches!(event.as_ref(), Trigger::Cast { by: Who::You, copies: false, .. }));
        if !haste_copy && rules.has(|item| matches!(item, cm::Effect::CopySpellWithHaste)) {
            p.push(
                self.slot.at(
                    "a haste-only spell copy requires one optional cast trigger per turn".into(),
                ),
            );
        }
        let FaceFacts {
            c,
            back,
            creature,
            land,
            instant_or_sorcery,
            transformed,
            entry_words,
            graveyard_sneak,
            ..
        } = self.face.facts;
        if rules.has(|test| matches!(test, Condition::EvidenceCollected))
            && !(instant_or_sorcery
                && !granted
                && matches!(a, AbilityDef::Spell(_))
                && c.abilities.iter().any(|ability| {
                    matches!(
                        ability,
                        AbilityDef::OptionalCost {
                            kind: cm::OptionalCostKind::CollectEvidence,
                            ..
                        }
                    )
                }))
        {
            p.push(
                self.slot
                    .at("evidence requires the same spell's linked additional cost".into()),
            );
        }
        let CastingCosts {
            additional,
            choices,
            fixed,
            optional,
            card_has_x,
            kicker_x,
            ..
        } = self.face.costs;
        let Grants {
            by_type,

            emblem,

            exile_choices,
            lasting,
            linked_prices,

            resolution_links,
            resolving_prices,
            ..
        } = &self.face.grants;
        let Origin {
            copied_partner,
            storm,
            carried,
            ..
        } = *origin;
        let SpellLinks {
            exile_uncast,
            cascade,
            stack_price,
            affinity,
            replicate,
            ripple,
            demonstrate,
            ..
        } = *spells;
        if rules.has(|item| matches!(item, Effect::EmbalmAtManaCost))
            && (!granted
                || !a.embalm_at_mana_cost()
                || !matches!(a,AbilityDef::Activated{cost,only_if:None,limit:None,reduce:None,equip:false,cycling:false,..}
                    if *cost==(Cost{exile_self:true,..Cost::default()})))
        {
            p.push(self.slot.at(
                "embalm at mana cost needs a granted graveyard activation with self exile".into(),
            ));
        }
        if rules.has(|cost: &Cost| cost.sacrifice_grantor)
            && !matches!(a,AbilityDef::Activated{cost,body:Body::Effect(Mode{effect:Effect::DealDamage{amount:Amount::Fixed(n),..},..}),..}
                if granted && *n>0 && !cost.mana.as_ref().is_some_and(cm::ManaCost::has_x)
                    && *a==cm::sacrifice_grantor_damage(cost.mana.clone(),*n)
                    && crate::validation::links::grants_while_equipped(c,i))
        {
            p.push(self.slot.at("sacrificing a grantor requires a damage activation granted by the attached Equipment".into()));
        }
        if rules.has(|r| matches!(r, cm::DamageTo::GrantingCaster))
            && !(granted
                && matches!(a, AbilityDef::Triggered {
                body: Body::Effect(Mode { effect: Effect::Seq(parts), .. }), ..
            } if matches!(parts.as_slice(), [_, Effect::LoseLife { amount: Amount::Fixed(n), .. }]
                if *n > 0 && *a == AbilityDef::granting_caster_damage(*n)))
                && c.abilities.contains(&AbilityDef::Spell(Body::Effect(
                    Mode::grant_damage_to_caster(i as u16),
                ))))
        {
            p.push(self.slot.at("damage to a granting caster requires a spell granting the paired sacrifice and life loss trigger".into()));
        }
        if rules.has(
            |e| matches!(e, Effect::Note(inner) if matches!(**inner, Effect::DamageEach { .. })),
        ) && (granted || !crate::validation::links::group_damage_exile(c, a))
        {
            p.push(
                self.slot.at(
                    "remembering group damage requires one linked exile replacement for the turn"
                        .into(),
                ),
            );
        }
        if rules.has(|r| matches!(r, ObjRef::Grantor))
            && !(granted && *a == AbilityDef::attack_fight_grant()
                && c.abilities.iter().any(|giver| matches!(giver, AbilityDef::Static {
                    affected: cm::Affected::All(s), effects, only_if: None,
                } if *s == cm::Selector {
                    types: vec![cm::CardType::Creature], other:true,..Default::default()
                } && matches!(effects.as_slice(), [cm::ContinuousEffect::GrantAbilities(ids)] if ids == &[i as u16]))))
        {
            p.push(self.slot.at("fighting a grantor requires an attack ability granted to the other creatures".into()));
        }
        if rules.has(|r| matches!(r, Amount::OtherEntrantsThisTurn(_)))
            && (granted
                || !matches!(a, AbilityDef::Triggered {
                    when: Trigger::Enters(cm::ObjFilter::Matching(entrant)),
                    intervening_if: None,
                    once_each_turn: false,
                    body: Body::Effect(Mode {
                        targets, groups,
                        effect: Effect::PutCounters {
                            what: ObjRef::Triggering, kind: cm::CounterKind::PlusOne,
                            count: Amount::OtherEntrantsThisTurn(kind),
                        }
                    })
                } if targets.is_empty() && groups.is_empty() && *entrant == cm::Selector {
                    subtypes: vec![kind.name().to_string()], controller: Who::You, ..Default::default()
                }))
        {
            p.push(self.slot.at("other entrants require the same controlled subtype and counters on the entrant".into()));
        }
        if rules.has(|r| matches!(r, Amount::GraveyardArrivalTypes))
            && (granted || !a.drains_for_library_group())
        {
            p.push(self.slot.at(
                "card types among graveyard arrivals require a grouped library trigger with life loss for each opponent".into(),
            ));
        }
        if rules.has(|r| matches!(r, Amount::SourceDamageByYouThisTurn))
            && (granted || *a != AbilityDef::draw_for_damage_on_departure())
        {
            p.push(self.slot.at(
                "damage totals by controller require the source's own departure trigger".into(),
            ));
        }
        if rules.has(|r| matches!(r, ObjRef::TargetedGraveyardCards))
            && (granted
                || !matches!(a,AbilityDef::Spell(Body::Effect(m)) if *m==Mode::copy_targeted_graveyard_spells()))
        {
            p.push(
                self.slot.at(
                    "a group of graveyard targets requires both cards and their mandatory copies"
                        .into(),
                ),
            );
        }
        if rules.has(|r| matches!(r, ObjRef::TargetedPermanents))
            && (granted || !crate::validation::links::delayed_group_phase(c, a))
        {
            p.push(
                self.slot
                    .at("a delayed phase-out requires one group of permanent targets".into()),
            );
        }
        // CR 123.6e. The optional placement and reward are one instruction
        // on this permanent's enters trigger. A copy gets its own choice.
        if rules.has(|e| {
            matches!(e, Effect::NameSticker(reward)
            if granted || !c.has_type(card_model::CardType::Creature) || *a!=reward.trigger())
        }) {
            p.push(
                self.slot
                    .at("a name-sticker reward needs the creature's own enters trigger".into()),
            );
        }
        // D-2255. Even a copied trigger refers to the printed pair.
        // Keep the attack check off the unconditional life changes.
        if rules.has(|e| {
            matches!(e, Effect::MeldAttacking(pair)
            if granted || c.layout != Layout::Meld || *a != pair.clone().attack_trigger())
        }) {
            p.push(
                self.slot
                    .at("an attacking meld requires the printed attack trigger".into()),
            );
        }
        match a {
            AbilityDef::ExileHandForMana(_) => {}
            AbilityDef::DevotionBonus=>{
                if granted || c.has_type(card_model::CardType::Instant) || c.has_type(card_model::CardType::Sorcery){
                    p.push(self.slot.at("a devotion modifier needs a printed permanent ability".into()));
                }
            }
            AbilityDef::RevealOpening{..}=>{
                if granted || c.token || c.abilities.iter().filter(|a|a.opening_action()).count()!=1{
                    p.push(self.slot.at("revealing a kept card needs a single printed opening action".into()));
                }
            }
            AbilityDef::BeginOnBattlefield { .. } => {
                if c.token
                    || c.has_type(card_model::CardType::Instant)
                    || c.has_type(card_model::CardType::Sorcery)
                    || c.creature_types.iter().any(|t| t == "Aura")
                    || c.abilities
                        .iter()
                        .filter(|a|a.opening_action())
                        .count()
                        != 1
                {
                    p.push(self.slot.at("opening action requires a non-Aura permanent card with just one such action".into()));
                }
            }
            AbilityDef::ChooseAsAttached => {} // Paired by the face check.
            AbilityDef::MorphSacrifice(cost) => {
                let supported = cost.sacrifice.as_ref().is_some_and(|sac| {
                    sac.count > 0 && matches!(sac.what.as_slice(), [sel]
                        if sel.types.len() + sel.subtypes.len() == 1
                            && *sel == (card_model::Selector {
                                types: sel.types.clone(),
                                subtypes: sel.subtypes.clone(),
                                other: sel.other,
                                ..Default::default()
                            }))
                }) && **cost == (Cost { sacrifice: cost.sacrifice.clone(), ..Cost::default() });
                if granted || !supported {
                    p.push(self.slot.at("morph by sacrifice requires a fixed count and a single type or subtype".into()));
                }
                check_cost(cost, true, &mut |m| p.push(self.slot.at(m)));
            }
            AbilityDef::TurnUp { cost, kind } => {
                if kind.face_down().is_none() {
                    p.push(self.slot.at(
                        "the mana cost of a manifested creature is not an ability".into(),
                    ));
                }
                if cost.has_x() || cost.symbols.is_empty() {
                    p.push(self.slot.at("turning face up requires a fixed mana cost".into()));
                }
            }
            AbilityDef::ReduceByCommanderCasts(kind) => {
                if granted || instant_or_sorcery || !matches!(kind,cm::AltKindName::Blitz|cm::AltKindName::Dash) {
                    p.push(self.slot.at("a commander cast discount needs a battlefield source and a blitz or dash price".into()));
                }
            }
            AbilityDef::CastOnlyFromYourGraveyard => {
                if granted || !c.abilities.iter().any(|ability|
                    matches!(ability, AbilityDef::PlayerRule {
                        who: Who::You, rule: cm::PlayerRule::PlayThisFrom(zones), only_if: None,
                    } if zones.as_slice() == [cm::PlayZone::Graveyard]))
                {
                    p.push(self.slot.at("a graveyard-only spell needs its own matching permission".into()));
                }
            }
            AbilityDef::CastIf(test) | AbilityDef::CantCastIf(test) => {
                if granted || matches!(test, card_model::PlayerComparison::LostLifeThisTurn { at_least: 0, .. } | card_model::PlayerComparison::YourFirstTurns(0)) {
                    p.push(self.slot.at("invalid casting prerequisite".into()));
                }
            }
            AbilityDef::CastTiming(t) => {
                if !matches!(
                    t,
                    card_model::Timing::DuringTurn { .. } | card_model::Timing::DuringPhase { .. }
                ) {
                    p.push(self.slot.at("casting restriction needs a turn or phase".into()));
                }
            }
            AbilityDef::Spell(body) => {
                if matches!(body,Body::Fused(_)) && (granted || c.layout!=Layout::Split || back.is_some()){
                    p.push(self.slot.at("fuse requires a combined split spell".into()));
                }
                if body.restriction().is_some() {
                    p.push(self.slot.at("a spell has no ability mode history".into()));
                }
                if body.modes().iter().any(|m|m.variable_targets()==Some(card_model::VariableTargets::OnePlusKicks))
                    && !c.abilities.iter().any(|a|matches!(a,AbilityDef::OptionalCost{kind:card_model::OptionalCostKind::Multikicker(0),..})){
                    p.push(self.slot.at("additional targets require multikicker".into()));
                }
                check_body(body, card_has_x, BodySource::Spell, &mut |m| p.push(self.slot.at(m)));
            }
            AbilityDef::KickedSpell(b) => {
                if granted
                    || !instant_or_sorcery
                    || c.layout != Layout::Normal
                    || back.is_some()
                    || card_has_x
                    || (b.is_modal() && c.abilities.iter().any(|a| matches!(a, AbilityDef::AdditionalCost(_))))
                    || !(matches!((c.spell_ability(), b), (Some(Body::Effect(_)), Body::Effect(_)))
                        || matches!((c.spell_ability(), b),
                        (Some(normal @ Body::Modal { min:1, max:1, modes, more:None, restriction:None, .. }),
                            Body::Modal { min:0, max, modes:paid, more:None, restriction:None, .. })
                            if !normal.grouped_modes() && !b.grouped_modes()
                                && modes == paid && usize::from(*max) == paid.len()))
                    || c.abilities
                        .iter()
                        .filter(|a| matches!(a, AbilityDef::KickedSpell(_)))
                        .count()
                        != 1
                    || !c.abilities.iter().any(|a| {
                        matches!(
                            a,
                            AbilityDef::OptionalCost {
                                kind: card_model::OptionalCostKind::Kicker,
                                ..
                            }
                        )
                    })
                    || c.abilities.iter().any(|a| {
                        !matches!(
                            a,
                            AbilityDef::KickedSpell(_)
                                | AbilityDef::Spell(_)
                                | AbilityDef::CastTiming(_)
                                | AbilityDef::AdditionalCost(_)
                                | AbilityDef::OptionalCost {
                                    kind: card_model::OptionalCostKind::Kicker,
                                    ..
                                }
                        )
                    })
                {
                    p.push(self.slot.at(
                        "kicker needs one spell with compatible choices and one kicker".into(),
                    ));
                }
                check_body(b, card_has_x, BodySource::Spell, &mut |m| p.push(self.slot.at(m)));
            }
            AbilityDef::Gift { promised, .. } => {
                if granted
                    || !instant_or_sorcery
                    || c.layout != Layout::Normal
                    || back.is_some()
                    || !matches!(c.spell_ability(), Some(Body::Effect(_)))
                    || !matches!(promised, Body::Effect(_))
                    || c.abilities
                        .iter()
                        .filter(|a| matches!(a, AbilityDef::Gift { .. }))
                        .count()
                        != 1
                    || c.abilities.iter().any(|a| {
                        !matches!(
                            a,
                            AbilityDef::Gift { .. }
                                | AbilityDef::Spell(_)
                                | AbilityDef::CastTiming(_)
                                | AbilityDef::AdditionalCost(_)
                        )
                    })
                {
                    p.push(self.slot.at(
                        "gift needs one nonmodal instant or sorcery with no other optional costs"
                            .into(),
                    ));
                }
                check_body(promised, card_has_x, BodySource::Other, &mut |m| p.push(self.slot.at(m)));
            }
            AbilityDef::Activated {
                cost,
                body,
                from,
                cycling,
                equip,
                reduce,
                timing,
                limit,
                ..
            } => {
                if let Some(tap) = &cost.tap_others
                    && tap.what.iter().any(|s| s.attachment == Some(cm::AttachmentFilter::Host))
                {
                    let host = cm::Selector {
                        types: vec![CardType::Creature],
                        controller: Who::You,
                        ..cm::Selector::default()
                    };
                    if granted || *from != ActivationZone::Battlefield
                        || tap.enchanted_creature_color().is_none()
                        || *cost != (Cost { tap_others: Some(tap.clone()), ..Cost::default() })
                        || c.enchant() != Some(TargetFilter::Permanent(vec![host]))
                    {
                        p.push(self.slot.at("tapping a colored host requires a printed Aura enchanting your own creature".into()));
                    }
                }
                if cost.exile_permanents.is_some()
                    && let Body::Effect(Mode{effect:Effect::Lasting{about:Some(ObjRef::Noted),abilities,..},..})=body
                    && (granted || !matches!(abilities.as_slice(),[permission]
                        if *a==cm::play_face_down_exile(*permission)
                         && c.granted.get(usize::from(*permission))==Some(&cm::play_exiled_cards())))
                {
                    p.push(self.slot.at("playing an exiled permanent payment requires one face-down permanent and ordinary play permission for this turn".into()));
                }
                if matches!(timing,card_model::Timing::AnyPlayer|card_model::Timing::OpponentSorcery) && (!cost.only_mana() || cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x) || *from!=ActivationZone::Battlefield || *cycling || *equip || granted || instant_or_sorcery || limit.is_some() || reduce.is_some()) {
                    p.push(self.slot.at("activation by a noncontroller needs a fixed mana cost on the battlefield".into()));
                }
                if let Some(card_model::ActivationCut::EnergyAlternative(other))=reduce {
                    if granted || instant_or_sorcery || other.energy == 0 || !matches!(
                        body, Body::Effect(Mode { effect: Effect::Reconfigure { .. }, .. })
                    ) {
                        p.push(self.slot.at("an alternative energy price needs a printed reconfigure ability".into()));
                    }
                    check_activation_cost(other,true,&mut |m|p.push(self.slot.at(m)));
                }
                if let Some(card_model::ActivationCut::TapAlternative(other))=reduce {
                    if *equip || *cycling || granted || instant_or_sorcery || *from!=ActivationZone::Battlefield
                        || !matches!(timing,card_model::Timing::Instant|card_model::Timing::Sorcery)
                        || !tap_alternative(cost,other){
                        p.push(self.slot.at("alternative activation needs distinct fixed mana prices and one tap".into()));
                    }
                    check_activation_cost(other,true,&mut |m|p.push(self.slot.at(m)));
                }
                if let Some(card_model::ActivationCut::EquipAlternative(other))=reduce {
                    // D-1806. One equip ability. Its normal mana price may
                    // instead be paid in mana, a card or a source counter.
                    let mana=|c:&Cost|c.only_mana() && c.mana.as_ref().is_some_and(|m| !m.has_x() && !m.symbols.is_empty());
                    let one_card=Cost{discard:Some(card_model::CostChoice{count:1,what:vec![card_model::Selector::default()]}),..Cost::default()};
                    let one_counter=Cost{remove_any:Some(Box::new(card_model::CounterCost{count:1,kind:None,permanents:None})),..Cost::default()};
                    if !*equip || *cycling || granted || instant_or_sorcery || limit.is_some()
                        || !mana(cost)||cost==other.as_ref() || !(mana(other)||**other==one_card||**other==one_counter) {
                        p.push(self.slot.at("unsupported alternative equip cost".into()));
                    }
                    check_activation_cost(other,true,&mut |m|p.push(self.slot.at(m)));
                }
                if matches!(reduce,Some(card_model::ActivationCut::EquipTargetColors|card_model::ActivationCut::EquipTargetPower|card_model::ActivationCut::EquipTargetCounters(_)))&&!*equip{
                    p.push(self.slot.at("only equip can discount by its target’s colors, power or counters".into()));
                }
                if limit.is_some_and(|l| l.exhaust && (l.times!=1 || l.each_turn || l.boast
                    || *timing==card_model::Timing::Loyalty || *from!=ActivationZone::Battlefield
                    || *cycling || *equip || granted || instant_or_sorcery)) {
                    p.push(self.slot.at("exhaust requires a single printed battlefield activation".into()));
                }
                if limit.is_some_and(|l| {
                    l.boast
                        && (l.times != 1
                            || !l.each_turn
                            || *timing != card_model::Timing::Instant
                            || *from != ActivationZone::Battlefield
                            || *cycling
                            || *equip
                            || !creature && !granted)
                }) {
                    p.push(self.slot.at(
                        "boast requires a creature activation once per turn".into()
                    ));
                }
                if (a.is_ninjutsu() || *from == ActivationZone::HandOrCommand)
                    && !((if granted {
                        *from == ActivationZone::Hand
                            && c.abilities.iter().any(|grant| grant.hand_creature_grant() == Some(i as u16))
                    } else {
                        // CR 702.49a, 508.4. A planeswalker may become a
                        // creature on entry. Combat uses its new types.
                        c.has_type(CardType::Creature)
                            || (*from == ActivationZone::Hand && c.has_type(CardType::Planeswalker))
                    })
                        && cost.mana.as_ref().is_some_and(|mana| {
                            !mana.symbols.is_empty()
                                && !mana.has_x()
                                && *a
                                    == AbilityDef::ninjutsu(
                                        mana.clone(),
                                        *from == ActivationZone::HandOrCommand,
                                    )
                        }))
                {
                    p.push(self.slot.at(
                        "ninjutsu requires an eligible source and its fixed costs".into(),
                    ));
                }
                if let Some(materials) = cost.craft_materials() {
                    let valid = cost.mana.as_ref().is_some_and(|mana| {
                        if mana.symbols.is_empty() || mana.has_x() {
                            return false;
                        }
                        if cost.craft_at_least() {
                            card_model::describe::craft_minimum_keyword(materials).is_some()
                                && *a == AbilityDef::craft_at_least(mana.clone(),materials.clone())
                        } else {
                            card_model::describe::craft_keyword(materials).is_some()
                                && *a == AbilityDef::craft(mana.clone(), materials.clone())
                        }
                    });
                    if granted || c.layout != Layout::Transform || back.is_some() || !valid {
                        p.push(self.slot.at("craft requires a fixed price on a transforming front with its own return ability".into()));
                    }
                }
                if (cost.saddle.is_some() || matches!(body, Body::Effect(mode) if mode.effect == Effect::Saddle))
                    && !cost.saddle.is_some_and(|n| n > 0 && *a == AbilityDef::saddle(n))
                {
                    p.push(self.slot.at("saddle requires a tap payment and sorcery timing".into()));
                }
                if let Some(threshold) = a.station_threshold()
                    && (threshold == 0 || *a != AbilityDef::station(threshold))
                {
                    p.push(self.slot.at(
                        "station requires its printed tap cost and sorcery timing".into(),
                    ));
                }
                // CR 606.2, 606.4. An ability granted by a nonwalker
                // still uses loyalty counters on the receiving permanent.
                let loyalty = |k: card_model::CounterKind| k == card_model::CounterKind::LOYALTY;
                let symbols = [
                    cost.add_counters.is_some_and(|(k, _)| loyalty(k)),
                    cost.remove_counters.is_some_and(|(k, _)| loyalty(k)),
                    cost.remove_x_counters.is_some_and(loyalty),
                ]
                .iter()
                .filter(|b| **b)
                .count();
                let only_symbol = *cost
                    == Cost {
                        add_counters: cost.add_counters,
                        remove_counters: cost.remove_counters,
                        remove_x_counters: cost.remove_x_counters,
                        ..Cost::default()
                    };
                if *timing == card_model::Timing::Loyalty
                    && (symbols != 1
                        || !only_symbol
                        || *from != ActivationZone::Battlefield
                        || !granted && !c.has_type(CardType::Planeswalker))
                {
                    p.push(self.slot.at(
                        "a battlefield loyalty ability requires one loyalty symbol and a planeswalker or a grant".into(),
                    ));
                }
                if *timing != card_model::Timing::Loyalty
                    && cost.add_counters.is_some_and(|(_, n)| n == 0)
                {
                    p.push(self.slot.at(
                        "a cost of zero counters is a loyalty ability's \"0\"".into()
                    ));
                }
                // CR 605.1a (2026-11-06), D-1821. Library movement
                // in the cost or the effect disqualifies the ability.
                // A direct, unconditional draw counts even if a
                // replacement or prohibition will stop it this game.
                let draws = matches!(body, Body::Effect(m) if matches!(&m.effect,
                    Effect::Seq(parts) if matches!(parts.last(), Some(Effect::Draw {
                        who: card_model::PlayerRef::You, amount: Amount::Fixed(1..)
                    }))));
                let targets = body.modes().iter().any(|m| !m.targets.is_empty());
                if *timing != card_model::Timing::Loyalty
                    && !targets
                    && cost.mill == 0
                    && !draws
                    && Rules::of(body).adds_mana()
                {
                    p.push(self.slot.at(
                        "an activated ability that adds mana with no target is a mana ability (CR 605.1a)"
                            .into(),
                    ));
                }
                // CR 113.6: the cost can name the card only where the ability works from.
                let on_battlefield = cost.remove_any.is_some()
                    || cost.tap
                    || cost.sacrifice_self
                    || cost.exiles_or_returns_source();
                let fits = match from {
                    ActivationZone::Battlefield => !cost.discard_self && !cost.exile_self,
                    ActivationZone::Hand if cost.exile_self => !granted && matches!(body,
                        card_model::Body::Effect(card_model::Mode{effect: Effect::UntilCastLandMana{..},..})),
                    ActivationZone::Hand | ActivationZone::HandOrCommand => {
                        !on_battlefield && !cost.exile_self
                    }
                    ActivationZone::Command=>!granted && c.has_type(CardType::Creature)
                        && cost.mana.as_ref().is_some_and(|m|!m.has_x()&&!m.symbols.is_empty()
                            && *a==AbilityDef::command_entry(m.clone())),
                    ActivationZone::Graveyard => !on_battlefield && !cost.discard_self,
                };
                if !fits {
                    p.push(self.slot.at(
                        "the cost uses the card in a zone the ability doesn't work from".into(),
                    ));
                }
                if matches!(
                    body,
                    card_model::Body::Effect(card_model::Mode {
                        effect: card_model::Effect::Reconfigure { .. },
                        ..
                    })
                ) && !cost.mana.as_ref().is_some_and(|mana| {
                    let pair = match reduce {
                        Some(card_model::ActivationCut::EnergyAlternative(other)) =>
                            card_model::reconfigure_with_energy(mana.clone(), other.energy),
                        _ => card_model::reconfigure(mana.clone()),
                    };
                    !mana.has_x()
                        && pair.contains(a)
                        && pair.iter().all(|part| c.abilities.contains(part))
                }) {
                    p.push(self.slot.at(
                        "reconfigure needs both sorcery-speed activations at the same cost".into(),
                    ));
                }
                if *equip {
                    // D-232. Exactly one target with a mandatory legal choice.
                    let valid = matches!(body, card_model::Body::Effect(m)
                        if m.groups.is_empty() && matches!(m.targets.as_slice(),
                        [TargetFilter::Permanent(v)] if !v.is_empty() && v.iter().all(|s|
                        s.controller==card_model::Who::You && s.types==[card_model::CardType::Creature]))
                        && matches!(m.effect,card_model::Effect::AttachThis{to:card_model::ObjRef::Target(0)})
                        || m.equips_planeswalker());
                    if !valid
                        || *from != ActivationZone::Battlefield
                        || *timing != card_model::Timing::Sorcery
                    {
                        p.push(self.slot.at(
                            "equip must attach to an eligible target you control at sorcery speed"
                                .into(),
                        ));
                    }
                }
                if a.encore_at_mana_value() && (!granted || *cost!=(Cost{
                    mana:cost.mana.clone(),exile_self:true,..Cost::default()
                }) || *cycling || *equip) {
                    p.push(self.slot.at("mana-value encore needs a granted graveyard activation with just X and self exile".into()));
                }
                if *cycling && !(*from == ActivationZone::Hand && cost.discard_self) {
                    p.push(self.slot.at(
                        "cycling is \"[cost], discard this card\" from the hand (CR 702.29a)"
                            .into(),
                    ));
                }
                if cost.pays_energy_x() {
                    let exact = |s:&card_model::Selector| matches!(s.mana_value_test.as_deref(),
                        Some(card_model::ManaValueTest::Exactly(card_model::Amount::X)));
                    let valid = matches!(body, Body::Effect(mode)
                        if mode.groups.is_empty()
                            && match mode.targets.as_slice() {
                                [] => true,
                                [TargetFilter::Permanent(sels)] => matches!(sels.as_slice(),[s] if exact(s)),
                                [TargetFilter::CardInGraveyard{cards,..}] => exact(cards),
                                _ => false,
                            });
                    if !valid || *from != ActivationZone::Battlefield {
                        p.push(self.slot.at("variable energy needs a battlefield activation with no target or one target of mana value X".into()));
                    }
                }
                if cost.removes_x_from_permanents() {
                    let valid = body.modes().iter().all(|m| m.groups.is_empty()
                        && match m.targets.as_slice() {
                            [] | [TargetFilter::Creature] => true,
                            [TargetFilter::Permanent(v)] => v.iter().all(card_model::Selector::exile_cost_filter),
                            _ => false,
                        });
                    if !valid || *from != ActivationZone::Battlefield {
                        p.push(self.slot.at("removing X counters requires a battlefield activation with independent permanent targets".into()));
                    }
                }
                if matches!(cost.choice_x.as_deref(), Some(card_model::ActivationChoice::SacrificeOtherCreatureManaValue))
                    && *a!=AbilityDef::sacrifice_for_larger_creature(){
                    p.push(self.slot.at("a mana value sacrifice needs a matching graveyard return".into()));
                }
                if cost.discards_mana_value_x() {
                    let valid = matches!(body, Body::Effect(mode)
                        if mode.groups.is_empty()
                            && match (cost.mana.is_some(),mode.targets.as_slice()) {
                                (false,[TargetFilter::SpellMatching(s)]) => matches!(
                                    s.mana_value_test.as_deref(),
                                    Some(card_model::ManaValueTest::Exactly(card_model::Amount::X))
                                ),
                                (true,[TargetFilter::AnyTarget]) => true,
                                _ => false,
                            });
                    if !valid || *from != ActivationZone::Battlefield {
                        p.push(self.slot.at("a mana value discard needs a single target and a bound X".into()));
                    }
                }
                let has_x = cost.mana.as_ref().is_some_and(|m| m.has_x())
                    || cost.remove_x_counters.is_some()
                    || cost.choice_x.is_some();
                if cost.life_x || cost.exile_x() || cost.blights_x() {
                    p.push(self.slot.at(
                        "paying X life, exiling X cards or blighting X is only a spell's additional cost".into(),
                    ));
                }
                if *cost == Cost::default() {
                    p.push(self.slot.at("activated ability with no cost".into()));
                }
                if cost.spend_chosen
                    && (granted
                        || *equip
                        || *cycling
                        || instant_or_sorcery
                        || c.abilities
                            .iter()
                            .filter(|a| {
                                matches!(
                                    a,
                                    AbilityDef::Replacement {
                                        replaces: Replaces::ThisEnters,
                                        with: ReplaceWith::Choose(card_model::ChoiceOf::Color)
                                    }
                                )
                            })
                            .count()
                            != 1)
                {
                    p.push(self.slot.at(
                        "activation must reference one color chosen on entry".into()
                    ));
                }
                check_activation_cost(cost,*from==ActivationZone::Battlefield,&mut |m|{
                    p.push(self.slot.at(m))
                });
                check_body(body, has_x, BodySource::Other, &mut |m| p.push(self.slot.at(m)));
            }
            AbilityDef::Mana {
                cost,
                instant_speed,
                once_each_turn,
                produce,
                spend,
                then,
                riders,
                only_if,
            } => {
                if let Some(index)=riders.when_spent
                    && !matches!(c.granted.get(usize::from(index)),Some(AbilityDef::Triggered {
                        when:Trigger::ManaSpent {..} | Trigger::ManaSpentOnSpellOrAbility, ..
                    }))
                {
                    p.push(self.slot.at("mana needs the linked delayed trigger".into()));
                }
                if matches!(produce,card_model::ManaProduce::DoublePool)
                    && (*cost!=Cost {tap:true, mana:cost.mana.clone(), ..Cost::default()}
                        || !cost.mana.as_ref().is_some_and(|m|matches!(m.symbols.as_slice(),[card_model::ManaSymbol::Generic(1..)]))
                        || *instant_speed || *once_each_turn || only_if.is_some()
                        || then.is_some() || spend.is_some() || !riders.is_none()) {
                    p.push(self.slot.at("pool doubling needs a tap and a fixed generic mana cost".into()));
                }
                if matches!(produce,card_model::ManaProduce::RevealForColorless{each:0,..}) {
                    p.push(self.slot.at("a reveal must add mana for each matching card".into()));
                }
                if let card_model::ManaProduce::CounterThenMana(kind) = produce
                    && (!matches!(kind,card_model::CounterKind::Named(_)) || kind.keyword().is_some()) {
                    p.push(self.slot.at("counter production needs a named nonkeyword counter".into()));
                }
                if matches!(produce, card_model::ManaProduce::ForPlayer(_) | card_model::ManaProduce::AnyForPlayer | card_model::ManaProduce::RevealForColorless{..} | card_model::ManaProduce::CounterThenMana(_))
                    && (*cost != Cost { tap: true, ..Cost::default() }
                        || *instant_speed || *once_each_turn || only_if.is_some()
                        || then.is_some() || spend.is_some() || !riders.is_none()) {
                    p.push(self.slot.at("mana with a recipient, hand reveal or counter instruction needs a plain tap".into()));
                }
                if cost.forage && (!mana_forage(cost,produce)||*once_each_turn || *instant_speed || only_if.is_some() || then.is_some() || spend.is_some() || !riders.is_none()){
                    p.push(self.slot.at("a forage mana price needs a tap and a fixed combination".into()));
                }
                let tap_tokens=mana_tap_tokens(cost,produce);
                if cost.choice_x.is_some() && (!tap_tokens || *once_each_turn || *instant_speed || then.is_some() || only_if.is_some() || spend.is_some() || !riders.is_none()){
                    p.push(self.slot.at("a variable token tap needs independent matching X production".into()));
                }
                let counter_x = mana_counter_x(cost, produce);
                if cost.remove_x_counters.is_some() && (!counter_x || *once_each_turn
                    || *instant_speed || then.is_some() || only_if.is_some() || !riders.is_none()) {
                    p.push(self.slot.at("a variable counter payment needs matching X mana".into()));
                }
                let counters = cost.energy > 0 || cost.remove_counters.is_some();
                if counters
                    && (!mana_counter_cost(cost, produce)
                        || then.as_ref().is_some_and(|e|!cost.sacrifice_after_last_counter(e))
                        || only_if.is_some()
                        || !riders.is_none())
                {
                    p.push(self.slot.at("a counter payment for mana requires a fixed yield, optionally followed by a last-counter sacrifice (D-252, D-535)".into()));
                }
                let exile=mana_creature_exile(cost,produce);
                if matches!(produce,card_model::ManaProduce::ExiledCreaturePlusOne)&&
                    (!exile||then.is_some()||only_if.is_some()||!riders.is_none()){
                    p.push(self.slot.at("mana from the exiled creature needs one creature exiled as its only cost".into()));
                }
                let plain = then.is_none() && only_if.is_none() && spend.is_none() && riders.is_none();
                let discards=plain && mana_discard_cost(cost,produce);
                let repeated = plain && (mana_filter(cost, produce)||mana_life_cost(cost,produce)||discards);
                // CR 605.2. The zero-yield activation can consume
                // the use alone, without any other cost or instruction.
                let limited_counters = *once_each_turn && mana_counter_limit(cost, produce);
                let free = cost.only_mana()
                    && cost.mana.as_ref().is_some_and(|m| m.mana_value() == 0)
                    && matches!(
                        produce,
                        card_model::ManaProduce::CombinationCounted { .. }
                            | card_model::ManaProduce::Counted { .. }
                            | card_model::ManaProduce::One(_)
                            | card_model::ManaProduce::AnyColor
                            | card_model::ManaProduce::OneOf(_)
                    );
                if *once_each_turn
                    && (granted
                        || *instant_speed
                        || then.is_some()
                        || spend.is_some()
                        || !riders.is_none()
                        || !matches!(only_if, None | Some(card_model::Condition::YourTurn))
                        || !(limited_counters || free || cost.only_mana() && mana_filter(cost, produce)))
                {
                    p.push(self.slot.at(
                        "unsupported payment or output for a once-per-turn mana ability"
                            .into(),
                    ));
                }
                if !(counters
                    || exile
                    || repeated
                    || *once_each_turn
                    || cost.tap
                    || cost.tap_others.is_some()
                    || cost.sacrifice_self
                    || cost.sacrifice.is_some())
                {
                    p.push(self.slot.at(
                        "a mana ability must tap, sacrifice, remove counters, pay life, discard or filter mana (D-066, D-252, D-522, D-523)"
                            .into(),
                    ));
                }
                if (cost.discard.is_some()&&!discards)
                    || cost.discard_self
                    || cost.exile_self
                    || cost.exiles_or_returns_source()
                    || (cost.exile_permanents.is_some()&&!exile)
                    || cost.exile_from_hand.is_some()
                    || cost.return_to_hand.is_some()
                    || (cost.exile_from_graveyard.is_some()
                        && (!mana_graveyard_exile(cost, produce)
                            || *once_each_turn
                            || *instant_speed
                            || only_if.is_some()
                            || then.is_some()
                            || spend.is_some()
                            || riders.uncounterable.is_some()
                            || riders.haste.is_some()
                            || riders.counters.is_some()))
                    || cost
                        .mana
                        .as_ref()
                        .is_some_and(|m| m.has_x() || m.has_phyrexian())
                    || cost.remove_any.is_some()
                    || cost.blight.is_some()
                    || cost.add_counters.is_some() && !limited_counters
                {
                    p.push(self.slot.at("a mana ability cost that isn't modelled (D-066)".into()));
                }
                if cost.tap_others.is_some()
                    && (!mana_tap_cost(cost, produce)
                        || then.is_some()
                        || only_if.is_some()
                        || !riders.is_none())
                {
                    p.push(self.slot.at("a group tap for mana requires a fixed yield and no additional instructions (D-239)".into()));
                }
                if cost.sacrifice.as_ref().is_some_and(|ch| ch.count != 1) {
                    p.push(self.slot.at(
                        "a mana ability that sacrifices more than one permanent (D-066)".into(),
                    ));
                }
                if let Some(haste) = &riders.haste
                    && !mana_haste_filter(&haste.spells)
                {
                    p.push(self.slot.at(
                        "mana gives haste to a creature spell, optionally of one creature type"
                            .into(),
                    ));
                }
                if cost.discard_hand {
                    // CR 601.2h. This payment lets the player order
                    // the discard, tap and sacrifice independently.
                    if !instant_speed
                        || *cost
                            != (Cost {
                                tap: cost.tap,
                                discard_hand: true,
                                sacrifice_self: true,
                                ..Default::default()
                            })
                        || !matches!(
                            produce,
                            card_model::ManaProduce::One(_)
                                | card_model::ManaProduce::OneOf(_)
                                | card_model::ManaProduce::AnyColor
                                | card_model::ManaProduce::Times { .. }
                        )
                        || then.is_some()
                        || spend.is_some()
                        || !riders.is_none()
                        || only_if.is_some()
                    {
                        p.push(self.slot.at("discarding your hand for mana requires instant timing, a self-sacrifice, an optional tap, and a fixed quantity of one type".into()));
                    }
                } else if cost.exert_self {
                    if !tap_exert_cost(cost) {
                        p.push(self.slot.at(
                            "exert for mana requires a tap cost plus optional fixed mana".into(),
                        ));
                    }
                } else if cost.untap.is_some() && repeated && mana_filter(cost,produce) {
                    check_activation_cost(cost,true,&mut |m|p.push(self.slot.at(m)));
                } else if !tap_tokens && !cost.forage {
                    check_cost(cost, false, &mut |m| p.push(self.slot.at(m)));
                }
                if produce.count() == 0 || produce.options().is_empty() {
                    p.push(self.slot.at("a mana ability that adds nothing".into()));
                }
                match produce {
                    card_model::ManaProduce::SourceColor
                    | card_model::ManaProduce::GraveyardColor { .. }
                        if *cost
                            != (Cost {
                                tap: true,
                                ..Default::default()
                            })
                            || then.is_some() =>
                    {
                        p.push(self.slot.at("a source or graveyard color requires a plain tap".into()));
                    }
                    card_model::ManaProduce::IfLinked{with:0,..} | card_model::ManaProduce::IfLinked{without:0,..}=>{
                        p.push(self.slot.at("both linked mana amounts must be positive".into()));
                    }
                    card_model::ManaProduce::ImprintedColor
                    | card_model::ManaProduce::IfLinked{..}
                    | card_model::ManaProduce::ExiledColors
                        if granted
                            || spend.is_some()
                            || then.is_some()
                            || !riders.is_none()
                            || only_if.is_some()
                            || *cost
                                != (Cost {
                                    tap: true,
                                    ..Default::default()
                                }) =>
                    {
                        p.push(self.slot.at("mana based on linked cards requires a printed tap with no other costs or instructions".into()));
                    }
                    card_model::ManaProduce::ReflectedCounted { amount, .. }
                        if then.is_some() || !mana_countable(amount, cost) =>
                    {
                        p.push(self.slot.at(
                            "counted reflected mana needs a stable count and no further instructions".into()
                        ));
                    }
                    card_model::ManaProduce::LandPlayed{..}
                    | card_model::ManaProduce::AnyColorIfCounter(_)
                    | card_model::ManaProduce::ReflectedCounted { .. }
                        if *cost
                            != (Cost {
                                tap: true,
                                ..Default::default()
                            }) =>
                    {
                        p.push(self.slot.at("conditional mana needs a plain tap cost".into()));
                    }
                    card_model::ManaProduce::Devotion if !devotion_cost(cost) => {
                        p.push(self.slot.at(
                            "devotion mana requires a tap with only an optional fixed mana cost"
                                .into(),
                        ));
                    }
                    card_model::ManaProduce::Fixed(v) if v.len() < 2 => {
                        p.push(self.slot.at("fixed mana of one symbol is `One`".into()))
                    }
                    card_model::ManaProduce::SacrificedLand if !mana_sacrificed_land(cost) || *instant_speed || *once_each_turn || spend.is_some() || then.is_some() || only_if.is_some() || !riders.is_none() => {
                        p.push(self.slot.at("reflecting a sacrificed land requires only a single land sacrifice".into()));
                    }
                    _ if produce.counts_sacrificed_value() => {
                        if !mana_sacrifice_value(cost,produce) || then.is_some() || only_if.is_some() || !riders.is_none() {
                            p.push(self.slot.at("mana from a sacrificed permanent needs a tap, one chosen sacrifice and one fixed mana type".into()));
                        }
                    }
                    // Counted as it resolves: tapping must not change the count, and
                    // nothing it sacrifices may (the planner counts before, D-066).
                    card_model::ManaProduce::Counted { amount, .. }
                    | card_model::ManaProduce::CombinationCounted { amount, .. }
                        if !counter_x && !tap_tokens && !mana_countable(amount, cost)
                            || (cost.sacrifice_self && !mana_from_sacrificed_counters(produce,cost))
                            || cost.sacrifice.is_some() =>
                    {
                        p.push(self.slot.at("counted mana must count what paying cannot change (D-066, D-102, D-764)".into()));
                    }
                    _ => {}
                }
                // CR 605.3b: the rest of a mana ability happens as it resolves. Only what
                // can't make the mana abilities used to pay a cost change is allowed
                // (D-066, D-528, D-757): controller damage or fixed
                // life changes, including life gained by each opponent,
                // a fixed counter instruction on the tapped source,
                // a plain roll or setting up a delayed trigger.
                if let Some(e) = then
                    && !mana_side_effect(e,cost)
                {
                    p.push(self.slot.at(format!(
                        "unsupported extra instruction on a mana ability (D-066, D-757): {e:?}"
                    )));
                }
                if let Some(r) = spend {
                    let filters =
                        !r.spells.is_empty() || !r.abilities.is_empty() || !r.sources.is_empty() || r.class_level_up || r.equip || r.freerunning || r.devoid || r.turn_face_up;
                    if r.cast_origin.is_some() {
                        if filters || r.cant_pay_generic || r.cant_cast_nonartifact || r.cost_contains_x {
                            p.push(self.slot.at("spell-origin mana cannot have additional spending restrictions".into()));
                        }
                    } else if r.cant_pay_generic {
                        // D-1230. Tapping for a fixed amount of known
                        // types can also fund another mana ability.
                        if filters || r.cant_cast_nonartifact || r.cost_contains_x
                            || *cost != (Cost { tap:true, ..Cost::default() })
                            || !(matches!(produce,card_model::ManaProduce::One(_) | card_model::ManaProduce::Fixed(_))
                                || matches!(produce,card_model::ManaProduce::Times{of,..} if of.len()==1))
                            || then.is_some() || !riders.is_none() {
                            p.push(self.slot.at("nongeneric mana requires a simple tap producing fixed mana without riders".into()));
                        }
                    } else if r.cost_contains_x {
                        if filters || r.cant_cast_nonartifact {
                            p.push(self.slot.at("the X cost restriction cannot be combined with other filters".into()));
                        }
                    } else if r.cant_cast_nonartifact {
                        // D-154: own mana usable on another mana ability is
                        // planned from a tap for one type, without riders.
                        if filters
                            || *cost
                                != (Cost {
                                    tap: true,
                                    ..Cost::default()
                                })
                            || !matches!(
                                produce,
                                card_model::ManaProduce::One(_)
                                    | card_model::ManaProduce::Times { .. }
                            )
                            || then.is_some()
                            || !riders.is_none()
                        {
                            p.push(self.slot.at("the nonartifact casting restriction requires a simple tap for one type of mana without riders".into()));
                        }
                    } else if !filters {
                        p.push(self.slot.at("mana that can be spent on nothing".into()));
                    }
                }
            }
            AbilityDef::AdditionalTrigger{sources,cause,include_spells,include_emblems,requires_story:true}
                if granted || instant_or_sorcery || *include_spells || *include_emblems || cause.is_some()
                    || !matches!(sources,card_model::ObjFilter::This|card_model::ObjFilter::Matching(_)) =>
                p.push(self.slot.at("an enduring story multiplier needs a permanent source filter".into())),
            AbilityDef::AdditionalTrigger{sources,cause,include_spells,include_emblems:true,..}
                if *sources!=card_model::ObjFilter::This || *include_spells || !matches!(cause,Some(card_model::TriggerCause::Dies(_))) =>
                p.push(self.slot.at("an emblem and source multiplier requires a death trigger".into())),
            AbilityDef::AdditionalTrigger{sources:filter @ card_model::ObjFilter::ThisMatchingOr{..},cause,include_spells,..}
                if *filter!=card_model::ObjFilter::equipped_or_equipment() || cause.is_some() || *include_spells =>
                p.push(self.slot.at("conditional source and attachment requires equipped permanent and its Equipment".into())),
            AbilityDef::CommanderLifeTax | AbilityDef::OpposingLandReduction(_) | AbilityDef::DoubleExplore | AbilityDef::DrawBeforeConnive | AbilityDef::AdditionalSpellCopy | AbilityDef::AdditionalTrigger { .. } | AbilityDef::SuppressEntryTriggers(_) | AbilityDef::SuppressCreatureDeathTriggers => {}
            // CR 605.1b (D-102): about permanents tapped for mana.
            AbilityDef::ManaTrigger { tapped, adds, .. } => {
                if let card_model::Affected::All(s) = tapped {
                    selector(s, &mut |m| p.push(self.slot.at(m)));
                }
                if matches!(
                    tapped,
                    card_model::Affected::InZones { .. } | card_model::Affected::Remembered
                ) {
                    p.push(self.slot.at("a triggered mana ability is about permanents".into()));
                }
                if let card_model::ManaExtra::Types(v) = adds
                    && v.is_empty()
                {
                    p.push(self.slot.at("a triggered mana ability that adds nothing".into()));
                }
            }
            AbilityDef::Exert { trigger, .. } => {
                if granted
                    || !c.has_type(CardType::Creature)
                    || trigger.is_some_and(|link| {
                        !matches!(
                            c.granted.get(usize::from(link)),
                            Some(AbilityDef::Triggered {
                                when: card_model::Trigger::ExertedByThisCost,
                                intervening_if: None,
                                once_each_turn: false,
                                ..
                            })
                        )
                    })
                {
                    p.push(self.slot.at("invalid exert permission or linked trigger".into()));
                }
            }
            AbilityDef::AllNonbasicLandTypes => {
                if granted || !c.has_type(CardType::Land) {
                    p.push(self.slot.at("a land subtype definition must be printed on a land".into()));
                }
            }
            AbilityDef::CreatureOutsideBattlefield { .. } => {
                if granted || !c.has_type(CardType::Planeswalker) || c.has_type(CardType::Creature) {
                    p.push(self.slot.at("outside-battlefield creature characteristics require a printed noncreature planeswalker".into()));
                }
            }
            AbilityDef::AdditionalCreatureTypes(types) => {
                if granted || !c.has_type(CardType::Creature) || types.is_empty() {
                    p.push(self.slot.at(
                        "a creature subtype definition must define types on its own creature card"
                            .into(),
                    ));
                }
            }
            AbilityDef::CrewPower(value) => {
                if matches!(value, card_model::CrewPower::Bonus(0) | card_model::CrewPower::CrewAndSaddleBonus(0))
                    || (instant_or_sorcery && !granted)
                {
                    p.push(self.slot.at("invalid creature crew contribution".into()));
                }
            }
            AbilityDef::ManaLifeTax(n) => {
                if *n == 0 || *n > i32::MAX as u32 || instant_or_sorcery || granted {
                    p.push(self.slot.at("invalid life increase on a permanent's mana abilities".into()));
                }
            }
            AbilityDef::TargetTax { amount, .. } => {
                if *amount == 0 || instant_or_sorcery && !granted {
                    p.push(self.slot.at("a targeting tax needs a positive amount and battlefield source".into()));
                }
            }
            AbilityDef::TargetLife(n) => {
                if *n == 0 || *n > i32::MAX as u32 {
                    p.push(self.slot.at("invalid life charge to target a permanent".into()));
                }
            }
            AbilityDef::IgnoreLegendRule(s) => {
                selector(s, &mut |m| p.push(self.slot.at(m)));
                if instant_or_sorcery && !granted {
                    p.push(self.slot.at("a legend-rule exemption requires a permanent".into()));
                }
            }
            AbilityDef::Commander(rule) => {
                if !copied_partner && (granted || c.token) {
                    p.push(self.slot.at("a commander rule must be printed on a card".into()));
                }
                if *rule == card_model::CommanderRule::ExemptAllColors
                    && (c.colors.as_deref()!=Some(&card_model::Color::ALL[..])
                        || c.layout != Layout::Normal)
                {
                    p.push(self.slot.at("an identity exception needs a face with an all-colors definition".into()));
                }
                if let card_model::CommanderRule::PartnerWith(name) = rule
                    && (name.trim().is_empty()
                        || instant_or_sorcery
                        || !c.abilities.contains(&card_model::partner_search(name)))
                {
                    p.push(self.slot.at(
                        "partner with requires a named card and its enters trigger on a permanent"
                            .into(),
                    ));
                }
            }
            AbilityDef::Suspend {
                n,
                mana,
                upkeep,
                last,
            } => {
                if granted
                    || land
                    || c.layout != Layout::Normal
                    || back.is_some()
                    || *n == 0
                    || mana.symbols.is_empty()
                    || mana.has_x()
                    || c.granted.get(usize::from(*upkeep))
                        != Some(&card_model::suspend_trigger(false))
                    || c.granted.get(usize::from(*last)) != Some(&card_model::suspend_trigger(true))
                    || c.abilities
                        .iter()
                        .filter(|a| matches!(a, AbilityDef::Suspend { .. }))
                        .count()
                        != 1
                {
                    p.push(self.slot.at("suspend requires one nonland face, a fixed cost and its two exile triggers".into()));
                }
            }
            AbilityDef::FlashTargetingControlledPermanent => {
                if granted || carried || c.layout!=Layout::Normal || back.is_some()
                    || !c.has_type(CardType::Sorcery)
                    || c.gift().is_some() || c.kicked_spell().is_some()
                    || !matches!(c.spell_ability(),Some(Body::Effect(mode)) if mode.groups.is_empty()
                        && matches!(mode.targets.as_slice(),[TargetFilter::Permanent(s)] if s.is_empty() || s.as_slice()==[card_model::Selector::default()]))
                {
                    p.push(self.slot.at("conditional flash needs a spell targeting one permanent".into()));
                }
            }
            AbilityDef::FlashTargetingCommander => {
                if granted || carried
                    || c.enchant() != Some(TargetFilter::Creature)
                    || c.spell_ability().is_some()
                    || c.gift().is_some()
                    || c.kicked_spell().is_some()
                {
                    p.push(self.slot.at("conditional flash needs a printed Aura with enchant creature".into()));
                }
            }
            AbilityDef::FlashWithSacrifice { .. } => {
                if granted
                    || !c.has_type(CardType::Enchantment)
                    || c.layout != Layout::Normal
                    || back.is_some()
                    || c.abilities
                        .iter()
                        .filter(|a| matches!(a, AbilityDef::FlashWithSacrifice { .. }))
                        .count()
                        != 1
                {
                    p.push(self.slot.at(
                        "flash with a cleanup sacrifice requires one instance on an enchantment"
                            .into(),
                    ));
                }
            }
            AbilityDef::LandManaBonus => {
                if granted
                    || instant_or_sorcery
                    || c.abilities
                        .iter()
                        .filter(|a| {
                            matches!(
                                a,
                                AbilityDef::Replacement {
                                    replaces: Replaces::ThisEnters,
                                    with: ReplaceWith::Choose(card_model::ChoiceOf::Color)
                                }
                            )
                        })
                        .count()
                        != 1
                {
                    p.push(self.slot.at("a land mana bonus needs a color chosen on entry".into()));
                }
            }
            AbilityDef::SpliceArcane(cost) => {
                if granted
                    || !instant_or_sorcery
                    || c.layout != Layout::Normal
                    || back.is_some()
                    || cost.has_x()
                    || cost.has_hybrid()
                    || cost.has_phyrexian()
                    || c.arcane_splice().is_none()
                {
                    p.push(self.slot.at("splice requires fixed mana and one independent targetless spell instruction".into()));
                }
            }
            AbilityDef::GraveyardWarp => {
                if granted || c.layout != Layout::Normal || back.is_some()
                    || !c.abilities.iter().any(|a| matches!(a,
                        AbilityDef::AlternativeCost(cost) if matches!(cost.kind, card_model::AltKind::Warp { .. })))
                {
                    p.push(self.slot.at("a printed graveyard warp permission requires a warp ability on the same card".into()));
                }
            }
            AbilityDef::GraveyardCounterCost(_) | AbilityDef::GraveyardLifeDiscard { .. } => {
                let price_ok = match a {
                    AbilityDef::GraveyardCounterCost(pay) => pay.count > 0
                        && pay.permanents.as_ref().is_some_and(|sels|
                            !sels.is_empty() && sels.iter().all(card_model::Selector::exile_cost_filter)),
                    AbilityDef::GraveyardLifeDiscard { life } => *life > 0 && *life <= i32::MAX as u32,
                    _ => unreachable!(),
                };
                if granted
                    || c.has_type(CardType::Land)
                    || c.layout != Layout::Normal || back.is_some()
                    || !price_ok
                    || c.abilities.iter().any(|a| matches!(a,
                        AbilityDef::AdditionalCost(_) | AbilityDef::AdditionalCostChoice(_)
                        | AbilityDef::OptionalCost { .. } | AbilityDef::ExileDiscount { .. }
                        | AbilityDef::AlternativeCost(_) | AbilityDef::Gift { .. }))
                {
                    p.push(self.slot.at("casting from the graveyard with an additional cost needs a single-faced spell and independent payment sources".into()));
                }
            }
            AbilityDef::MayhemPlay => {
                if granted || !c.has_type(CardType::Land) || c.layout!=Layout::Normal || back.is_some(){
                    p.push(self.slot.at("unpriced mayhem requires a printed single-faced land".into()));
                }
            }
            AbilityDef::JumpStart => {
                if granted || !instant_or_sorcery || c.layout!=Layout::Normal || back.is_some() {
                    p.push(self.slot.at("jump-start needs a printed instant or sorcery on one face".into()));
                }
            }
            AbilityDef::Aftermath => {
                if granted
                    || !instant_or_sorcery
                    || !(c.layout == Layout::Split || back == Some(Layout::Split))
                {
                    p.push(self.slot.at(
                        "aftermath requires the second half of a split spell".into()
                    ));
                }
            }
            AbilityDef::Cipher{..}=>{
                if granted || !instant_or_sorcery || c.layout!=Layout::Normal || back.is_some()
                    || c.abilities.iter().filter(|a|matches!(a,AbilityDef::Cipher{..})).count()!=1
                    || !c.abilities.iter().all(|a|matches!(a,AbilityDef::Cipher{..}|AbilityDef::Spell(_)|AbilityDef::AdditionalCost(_)))
                    || Rules::of(&c.abilities).moves_resolving_spell(){
                    p.push(self.slot.at("cipher needs a single-face spell with no other destination".into()));
                }
            }
            AbilityDef::Paradigm{..}=>{
                if granted || !instant_or_sorcery || c.layout!=Layout::Normal || back.is_some()
                    || c.abilities.iter().filter(|a|matches!(a,AbilityDef::Paradigm{..})).count()!=1
                    || !c.abilities.iter().all(|a|matches!(a,AbilityDef::Paradigm{..}|AbilityDef::Spell(Body::Effect(_))|AbilityDef::AdditionalCost(_)))
                    || Rules::of(&c.abilities).moves_resolving_spell(){
                    p.push(self.slot.at("paradigm needs a single-face spell with one fixed identity and destination".into()));
                }
            }
            AbilityDef::Rebound { .. } => {
                if !granted && (!instant_or_sorcery || c.layout != Layout::Normal || back.is_some()) {
                    p.push(self.slot.at("rebound on an instant or sorcery with one face".into()));
                }
            }
            AbilityDef::DrawDuringOpponentsDrawSteps=>{
                p.push(self.slot.at("drawing during opposing draw steps requires an emblem".into()));
            }
            AbilityDef::UntapOtherPlayer { what, .. } => {
                use card_model::UntapSubject;
                if !granted && instant_or_sorcery {
                    p.push(self.slot.at("an untap step rule requires a permanent".into()));
                }
                match what {
                    UntapSubject::This => {}
                    UntapSubject::Matching(s) if s.controller == card_model::Who::You => {
                        selector(s, &mut |m| p.push(self.slot.at(m)))
                    }
                    _ => p.push(self.slot.at(
                        "untapping during another player's step requires permanents you control"
                            .into(),
                    )),
                }
            }
            AbilityDef::DoesntUntap { what, .. } => {
                if instant_or_sorcery {
                    p.push(self.slot.at("an untap step restriction requires a permanent".into()));
                }
                if let card_model::UntapSubject::Matching(s) = what {
                    selector(s, &mut |m| p.push(self.slot.at(m)));
                }
            }
            AbilityDef::AsTransformsChooseOpponent=>{
                if !transformed || granted || instant_or_sorcery || c.abilities.iter().filter(|a| matches!(a,AbilityDef::AsTransformsChooseOpponent)).count()!=1 {
                    p.push(self.slot.at("choosing an opponent as a permanent transforms requires one choice on a transforming back face".into()));
                }
            }
            AbilityDef::AsTransformsEmblem{abilities}=>{
                if !transformed || granted || instant_or_sorcery || abilities.is_empty() {
                    p.push(self.slot.at("an as-transforms emblem needs abilities on a transforming back face".into()));
                }
            }
            AbilityDef::OpponentsCantTargetEnchanted | AbilityDef::CantTurnEnchantedFaceUp=>{
                if granted || c.enchant()!=Some(TargetFilter::Creature){
                    p.push(self.slot.at("a prohibition for the enchanted creature requires a creature Aura".into()));
                }
            }
            AbilityDef::OpponentsCantTarget=>{
                if !carried {
                    p.push(self.slot.at("a prohibition on targeting by opponents needs a lasting effect".into()));
                }
            }
            AbilityDef::CantCounterOrTargetWithSpells(colors)=>{
                if !carried || colors.is_empty() || colors.iter().enumerate().any(|(i,c)|colors[..i].contains(c)){
                    p.push(self.slot.at("spell color restrictions need a lasting effect with distinct colors".into()));
                }
            }
            AbilityDef::CantCopyThisSpell => {
                if granted || c.has_type(CardType::Land) {
                    p.push(self.slot.at("a prohibition on copying this spell requires a printed spell ability".into()));
                }
            }
            AbilityDef::CantBeCounteredAtX(n) | AbilityDef::CantPreventDamageAtX(n) => {
                if !instant_or_sorcery || granted || *n == 0 || !c.mana_cost.as_ref().is_some_and(card_model::ManaCost::has_x) {
                    p.push(self.slot.at("a spell prohibition at a positive X needs an instant or sorcery with X in its mana cost".into()));
                }
            }
            AbilityDef::KeepMarkedDamage { creatures } => {
                if granted || instant_or_sorcery || (creatures.is_none() && !c.has_type(CardType::Creature)) {
                    p.push(self.slot.at("keeping damage at cleanup needs a battlefield rule about this creature or a group of creatures".into()));
                }
            }
            AbilityDef::CantPreventDamage(scope)=>{
                if !(carried && *scope==card_model::Unpreventable::All) && (instant_or_sorcery || granted) {
                    p.push(self.slot.at("unpreventable damage needs a battlefield rule or a global lasting effect".into()));
                }
            }
            AbilityDef::CantEnterFrom{..}=>{
                if instant_or_sorcery || granted {
                    p.push(self.slot.at("an entry prohibition must be on a permanent".into()));
                }
            }
            AbilityDef::CantRemoveStunCounters(_)=>{
                if instant_or_sorcery || granted {
                    p.push(self.slot.at("a stun counter prohibition must be on a permanent".into()));
                }
            }
            AbilityDef::CantPutCounters{on,..}=>{
                if instant_or_sorcery || granted || on.as_ref().is_some_and(|s| {
                    s.types.is_empty()
                        || s.types.iter().any(|t|matches!(t,CardType::Instant|CardType::Sorcery|CardType::Kindred))
                        || *s!=(card_model::Selector{
                            types:s.types.clone(),controller:s.controller,..Default::default()
                        })
                }){
                    p.push(self.slot.at("a counter prohibition requires this permanent or permanent types by controller".into()));
                }
            }
            AbilityDef::DamageAsWither=>{
                if instant_or_sorcery || granted {
                    p.push(self.slot.at("damage as though its source had wither needs a permanent".into()));
                }
            }
            AbilityDef::OpponentsCantCauseSacrifice=>{
                if instant_or_sorcery || granted{
                    p.push(self.slot.at("a prohibition on opposing sacrifices needs a permanent".into()));
                }
            }
            AbilityDef::CantMoveFromTrigger{on,..}=>{
                selector(on, &mut |m| p.push(self.slot.at(m)));
                if instant_or_sorcery || granted || on.controller != card_model::Who::You {
                    p.push(self.slot.at("a trigger restriction needs a permanent and permanents you control".into()));
                }
            }
            AbilityDef::EquipMinimumPower(minimum) => {
                if *minimum == 0 || granted || !c.card_types.contains(&CardType::Artifact)
                    || !c.creature_types.iter().any(|t| t=="Equipment")
                {
                    p.push(self.slot.at("a minimum power for attachment requires a positive threshold and an Equipment".into()));
                }
            }
            AbilityDef::CantSacrifice{equipped}=>{
                let group = carried && !*equipped && c.abilities.iter().any(|a| matches!(a,
                    AbilityDef::Spell(Body::Effect(Mode{ effect:Effect::BorrowOpponentCreatures{sacrifice,..},.. }))
                    if usize::from(*sacrifice)==i));
                if (instant_or_sorcery && !group)||(*equipped&&!c.creature_types.iter().any(|t|t=="Equipment")){
                    p.push(self.slot.at("a sacrifice prohibition requires its permanent or equipped creature".into()));
                }
            }
            AbilityDef::DoesntUntapDuringStep | AbilityDef::DoesntUntapNext | AbilityDef::DoesntUntapAtTargetStep | AbilityDef::SkipNextUntapStep => {
                if !carried {
                    p.push(self.slot.at(
                        "an untap-step restriction must be a lasting effect".into()
                    ));
                }
            }
            AbilityDef::CantBeRegenerated(affected) => {
                if let card_model::Affected::All(s) = affected {
                    selector(s, &mut |m| p.push(self.slot.at(m)));
                }
            }
            AbilityDef::SpellsAndAbilitiesCantBeCountered=>{
                if granted || instant_or_sorcery {
                    p.push(self.slot.at("countering all spells and abilities must be prohibited by a permanent".into()));
                }
            }
            AbilityDef::CantBeCountered { spells } => {
                if spells.is_none() && c.card_types.iter().all(|t| *t == CardType::Land) {
                    p.push(self.slot.at("a land is never a spell (CR 305.1)".into()));
                }
            }
            AbilityDef::FromZone { zone, ability } => {
                let fits = *zone == ActivationZone::Graveyard
                    && !granted
                    && matches!(&**ability, AbilityDef::Static {
                        affected: card_model::Affected::All(sel),
                        effects,
                        ..
                    } if !sel.looks_at_pt()
                        && effects.iter().all(|e| !matches!(
                            e,
                            card_model::ContinuousEffect::SetPTBy { .. }
                        )));
                if !fits {
                    p.push(self.slot.at(
                        "only a static ability about permanents works from a graveyard".into(),
                    ));
                }
            }
            AbilityDef::PlayerRule { who, rule, .. } => {
                use card_model::PlayerRule as R;
                match rule {
                    R::IgnoreHexproof{..} | R::DisableCreatureWard if *who!=Who::Opponent=>{
                        p.push(self.slot.at("targeting exceptions need opposing players".into()));
                    }
                    R::CantGetCounters(Some(kind)) if !player_counter(*kind) =>{
                        p.push(self.slot.at("counter prohibition on players needs a player counter kind".into()));
                    }
                    R::ZoneSpell(card_model::ZoneSpell::GraveyardCreatureThisTurn | card_model::ZoneSpell::GraveyardCreatureForage { .. } | card_model::ZoneSpell::GraveyardCreatureFinality { .. } | card_model::ZoneSpell::MilledThisTurn | card_model::ZoneSpell::GraveyardTargetThisTurn {..} | card_model::ZoneSpell::RememberedGraveyardCard | card_model::ZoneSpell::AnyGraveyardSpellsThisTurn {..} | card_model::ZoneSpell::ExiledThisTurn {..}) => {
                        if *who != Who::You || !carried || !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) {
                            p.push(self.slot.at("a temporary casting allowance must be a resolved rule for you".into()));
                        }
                    }
                    R::ZoneSpell(card_model::ZoneSpell::ExiledArtifactWithAffinity{affinity}) => {
                        if !carried || a.exile_affinity_grant()!=Some(*affinity)
                            || c.granted.get(usize::from(*affinity))!=Some(&AbilityDef::artifact_affinity())
                            || lasting.iter().filter(|&&index|index==i).count()!=1
                            || !c.abilities.iter().any(|parent|crate::validation::links::grants_affinity_to_exile(parent,i)) {
                            p.push(self.slot.at("an affinity permission needs a single top-card exile group and its own artifact reduction".into()));
                        }
                    }
                    R::ZoneSpell(card_model::ZoneSpell::OwnedExile{..}) => {
                        if !carried || a.owner_exile_increase().is_none() {
                            p.push(self.slot.at("owner play must be a resolved permission covering each owner".into()));
                        }
                    }
                    R::ZoneSpell(card_model::ZoneSpell::LinkedCreatureCounters { count: 0 }) => p.push(self.slot.at(
                        "a linked counter payment needs a positive count".into())),
                    R::ZoneSpell(card_model::ZoneSpell::SharedExile) => {
                        if !a.shared_exile() || granted || instant_or_sorcery {
                            p.push(self.slot.at("a shared play permission needs a permanent and the active player".into()));
                        }
                    }
                    R::ZoneSpell(card_model::ZoneSpell::GraveyardCreatureForExile { others: 0 }) =>
                        p.push(self.slot.at("the graveyard permission must exile a positive number of cards".into())),
                    R::ZoneSpell(card_model::ZoneSpell::TopManaValueMinimum{min_mana_value:0})=>p.push(self.slot.at(
                        "a minimum library spell permission needs a positive minimum".into())),
                    R::ZoneSpell(scope) if *who!=Who::You||granted&&*scope!=card_model::ZoneSpell::GraveyardForLand||instant_or_sorcery||
                        !matches!(a,AbilityDef::PlayerRule{only_if,..}if *only_if==scope.your_turn().then_some(Condition::YourTurn))
                        || scope.library()&&!c.abilities.iter().any(|x|matches!(x,AbilityDef::PlayerRule{who:Who::You,rule:R::LookAtTopCard,only_if:None,..}))=>{
                        p.push(self.slot.at("limited casts need the right timing and independent library visibility".into()));
                    }
                    R::GraveyardPlay(kind)
                        if *who != Who::You
                            || granted
                            || instant_or_sorcery
                            || matches!(
                                kind,
                                CardType::Instant | CardType::Sorcery | CardType::Kindred
                            )
                            || !matches!(
                                a,
                                AbilityDef::PlayerRule {
                                    only_if: Some(Condition::YourTurn),
                                    ..
                                }
                            ) =>
                    {
                        p.push(self.slot.at(
                            "a graveyard allowance needs a permanent type and your turn".into(),
                        ));
                    }
                    R::UntapLimit {what, count} if *count==0 || !what.simple_branch()
                        || what.other || what.controller!=Who::Any || instant_or_sorcery || granted =>
                        p.push(self.slot.at("untap limits need a positive count and a permanent filter".into())),
                    R::AdditionalVote{..} if granted || instant_or_sorcery || *who!=Who::You
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) =>
                        p.push(self.slot.at("an additional vote must be an unconditional rule for the controller".into())),
                    R::ChooseAttackers if !granted || *who != Who::Any
                        || !matches!(a, AbilityDef::PlayerRule { only_if:None, .. }) =>
                        p.push(self.slot.at("an attacker choice must be an unconditional resolving effect on all players".into())),
                    R::ChooseBlocks{attacking_player} if *attacking_player == granted
                        || (*attacking_player && (*who != Who::Any || instant_or_sorcery))
                        || *who == Who::You
                        || !matches!(a, AbilityDef::PlayerRule { only_if:None, .. }) =>
                        p.push(self.slot.at("a blocker declaration must name the attacking player on a permanent or the controller of a resolving effect".into())),
                    R::SearchBanUntilPaid(n) if *n==0 || granted || instant_or_sorcery || *who!=Who::Any
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) =>
                        p.push(self.slot.at("a search restriction with an exception needs a positive mana price for each player and a permanent source".into())),
                    R::SearchTopFour | R::CantSearchLibraries | R::CantCauseOwnSearch if granted || instant_or_sorcery || *who!=Who::Opponent
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) =>
                        p.push(self.slot.at("a library search limit must be an unconditional rule for opponents".into())),
                    R::ControlSearch | R::ExileFound if granted || instant_or_sorcery || *who!=Who::Opponent
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})
                        || ![R::ControlSearch, R::ExileFound].iter().all(|want| c.abilities.iter().any(|other| matches!(other,
                            AbilityDef::PlayerRule{who:Who::Opponent,rule,only_if:None} if rule == want))) =>
                        p.push(self.slot.at("search control and found-card exile require a pair of static abilities for opponents".into())),
                    R::SourceActivationMana(_) if granted || instant_or_sorcery || *who!=Who::You
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "source activation spending must be unconditional for the controller".into())),
                    R::CreatureActivationMana if granted || instant_or_sorcery || *who!=Who::You
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "creature activation spending must be unconditional for the controller".into())),
                    R::RadiationGain if granted || instant_or_sorcery || *who!=Who::You
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "radiation gain requires a permanent's controller".into())),
                    R::PlaneswalkerSpellMana if granted || instant_or_sorcery || *who!=Who::You
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "planeswalker spending must be unconditional for the controller".into())),
                    R::SpendManaAs{creature_spells,..} if granted || instant_or_sorcery || *who==Who::Opponent
                         || (*creature_spells && *who!=Who::You)
                         || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                            "a spending permission must reference its controller or all players without another condition".into())),
                    R::KeepUnspent(mana) if (granted || instant_or_sorcery) &&
                      !(carried && *who==Who::You && mana.is_some()) ||
                      !matches!((who,mana),(Who::You,Some(_))|(Who::Any,None))
                      || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "retain one color for the controller or all mana for all players".into())),
                    R::CreatureOffspring { cost,trigger } if granted || instant_or_sorcery
                        || cost.has_x() || cost.symbols.is_empty() || a.offspring_grant(*trigger).is_none()
                        || c.granted.get(usize::from(*trigger)) != Some(&cm::offspring_trigger()) =>
                        p.push(self.slot.at("offspring needs one grant to the controller's creature spells, a fixed mana price and its entry trigger".into())),
                    R::KeepZeroLoyalty if granted || carried || instant_or_sorcery || *who!=Who::You ||
                        !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                            "zero loyalty protection requires a permanent and its controller".into())),
                    R::AdditionalSpellLimit(n) if *n==0 || !carried || *who!=Who::You ||
                        !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) ||
                        lasting.iter().filter(|&&index|index==i).count()!=1 ||
                        !c.abilities.iter().any(|ability|Rules::of(ability).has(|v|matches!(v,
                            Effect::Lasting{abilities,about:None,until_end_of_turn:true,while_source:false,
                                until_your_next_turn:false,until_your_turn_begins:false,until_your_next_end_step:false}
                                if abilities.as_slice()==[i as u16])))=>p.push(self.slot.at(
                            "a further spell limit requires a positive count for the rest of this turn".into())),
                    R::CastOneExiledSpell if !carried || *who!=Who::You ||
                        !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) ||
                        !c.abilities.iter().any(|ability|gives_top_exile(ability,i,true)) ||
                        lasting.iter().filter(|&&index|index==i).count()!=1 ||
                        rules.count(|item|matches!(item,cm::PlayerRule::CastOneExiledSpell))!=1=>p.push(self.slot.at(
                            "one cast from exile needs a top-card exile through your next turn".into())),
                    R::PlayLatestExile if !carried || *who!=Who::You ||
                        !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) ||
                        !c.abilities.iter().any(|ability|gives_top_exile(ability,i,false)) ||
                        lasting.iter().filter(|&&index|index==i).count()!=1 ||
                        rules.count(|item|matches!(item,cm::PlayerRule::PlayLatestExile))!=1=>p.push(self.slot.at(
                            "playing the last exile requires one new card from the controller's library per activation".into())),
                    R::PlayOthersMarked(_) if granted || instant_or_sorcery || *who!=Who::You
                        || !matches!(a,AbilityDef::PlayerRule{only_if:Some(card_model::Condition::YourTurn),..})=>p.push(self.slot.at(
                        "playing marked cards in exile requires a permanent and its controller's turn".into())),
                    R::PlayThose{zone,cards,any_type,any_color,or_exile,colorless_as_color:true}
                        if !granted||*any_type||*any_color||*or_exile||*who!=Who::You||*zone!=card_model::PlayZone::Exile
                        ||cards.is_empty()||!card_model::Selector::all_spells(cards)
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "spending colorless mana as a color requires a cast-only permission in exile".into())),
                    R::PlayThose{zone,cards,or_exile:true,any_type,any_color,..}
                        if !granted||*any_type||*any_color||*who!=Who::You||*zone!=card_model::PlayZone::Graveyard
                        || !cards.is_empty() || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "playing milled cards needs one unconditional graveyard or exile permission".into())),
                    R::PlayThose{zone,cards,any_type,any_color:true,..} if !granted||*any_type||*who!=Who::You||*zone!=card_model::PlayZone::Exile
                        || !card_model::Selector::all_spells(cards)
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "spending mana of any color requires an exile play or cast permission".into())),
                    R::PlayThose{zone,cards,any_type:true,..} if !granted||*who!=Who::You||*zone!=card_model::PlayZone::Exile
                        || !card_model::Selector::all_spells(cards)||!matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "spending mana of any type requires permission for all spells on the exiled cards".into())),
                    R::AdditionalLoyalty(n) if !carried||*who!=Who::You||*n==0
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "additional loyalty activations require a positive lasting permission for its controller".into())),
                    R::LoyaltyTwice{..} if carried && *who==Who::You && matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>{},
                    R::RaiseLoyaltyCost if granted || instant_or_sorcery || *who!=Who::You || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at("a loyalty cost increase needs its permanent's controller".into())),
                    R::AdditionalSurveil(n) if *n==0 || granted || instant_or_sorcery || *who!=Who::You || !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) => p.push(self.slot.at("surveil increase requires a positive optional amount for the permanent controller".into())),
                    R::RevealFirstDraw { .. } if granted || instant_or_sorcery || *who != Who::You
                        || !crate::validation::links::first_draw_reveal(c) =>
                        p.push(self.slot.at("a mandatory first-draw reveal needs its own linked triggers".into())),
                    R::CascadeLand if granted || instant_or_sorcery || *who != Who::You
                        || !matches!(a, AbilityDef::PlayerRule { only_if: None, .. }) =>
                        p.push(self.slot.at("an as-you-cascade land offer requires the permanent's controller".into())),
                    R::PlotTop if granted || instant_or_sorcery || *who!=Who::You
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})
                        || !c.abilities.iter().any(|a|matches!(a,AbilityDef::PlayerRule{
                            who:Who::You,rule:R::LookAtTopCard,only_if:None
                        }))=>p.push(self.slot.at("plotting from the library requires the permanent's own top-card visibility".into())),
                    R::HandRevealed if granted || instant_or_sorcery || !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) => p.push(self.slot.at("revealed hands require an unconditional permanent rule".into())),
                    R::ForetellHand if granted || instant_or_sorcery || *who!=Who::You || !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) => p.push(self.slot.at("foretell grant requires the permanent controller's hand".into())),
                    R::LoyaltyInstantForSubtype(kind) if kind.is_empty() || !kind.chars().all(|c|c.is_alphabetic()||matches!(c,'-'|'\'')) ||
                        !carried || *who!=Who::You || !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) ||
                        !c.abilities.iter().any(|ability|Rules::of(ability).has(|v|matches!(v,
                            Effect::Lasting {abilities,about:None,until_end_of_turn:true,while_source:false,until_your_next_turn:false,until_your_turn_begins:false,until_your_next_end_step:false}
                            if abilities.contains(&(i as u16)))))=>p.push(self.slot.at(
                         "a subtype loyalty permission requires a player and the rest of this turn".into())),
                    R::PlaneswalkerLoyaltyInstant if !granted || !emblem.contains(&i) || *who!=Who::You
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "planeswalker timing requires an emblem for its controller".into())),
                    R::LoyaltyInstant if !granted && !instant_or_sorcery && *who == Who::You
                        && matches!(a,AbilityDef::PlayerRule{only_if:Some(cond),..} if *cond == card_model::entered_this_turn())=>{},
                    R::LoyaltyInstant|R::LoyaltyTwice{..} if granted||instant_or_sorcery||*who!=Who::You
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "a loyalty permission needs its permanent’s controller".into())),
                    R::EquipInstant{your_turn}|R::FirstEquipZero{your_turn} if granted||instant_or_sorcery||*who!=Who::You
                        || !matches!(a,AbilityDef::PlayerRule{only_if,..}
                            if only_if.is_none() || !*your_turn && *only_if == Some(Condition::enduring_story()))=>p.push(self.slot.at(
                        "an equip permission needs its permanent’s controller".into())),
                    R::CantPayLifeForActions{..}|R::CantSacrificeForActions{..}
                        if *who!=Who::Any || granted || instant_or_sorcery || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>
                        p.push(self.slot.at("a casting and activation payment prohibition requires an unconditional rule for all players".into())),
                    R::PayLifeForBlack if *who!=Who::You || granted || instant_or_sorcery
                      || !matches!(a,AbilityDef::PlayerRule{only_if:None,..})=>p.push(self.slot.at(
                        "paying life for black requires an unconditional rule for this permanent’s controller".into())),
                    R::BoastTwice if *who != Who::You || granted || instant_or_sorcery => p.push(
                        self.slot.at("a boast allowance must affect its permanent's controller".into()),
                    ),
                    R::AdditionalLandPlaysX if !carried => p.push(self.slot.at("a variable land play allowance needs a lasting rule".into())),
                    R::AdditionalLandPlays(0) => p.push(self.slot.at("no additional land".into())),
                    R::PlayAffectedLibraryTop if !carried || *who!=Who::You
                        || !matches!(a,AbilityDef::PlayerRule{only_if:None,..}) => p.push(
                            self.slot.at("access to an affected library requires a lasting permission for you".into())
                        ),
                    R::PlayFrom { cards, .. } => {
                        // The cards are in the player's own zone: whose they are and what
                        // is on the battlefield isn't asked (`card_matches`).
                        if cards.is_empty()
                            || cards.iter().any(|s| {
                                s.controller != Who::Any
                                    || s.owner != Who::Any
                                    || s.other
                                    || s.tapped.is_some()
                                    || s.attacking.is_some()
                                    || s.blocking.is_some()
                            })
                        {
                            p.push(self.slot.at(
                                "cards a rule lets a player play: card properties only".into()
                            ));
                        }
                    }
                    R::PlayThisGraveyardCard if !granted || *a != cm::graveyard_play_grant() =>
                        p.push(self.slot.at("a temporary play permission must be granted to the graveyard card".into())),
                    R::PlayThisFrom(zones) if zones.is_empty() || *who != Who::You => p.push(self.slot.at(
                        "\"cast this card from …\" names zones, for its owner".into(),
                    )),
                    // D-109: spells judged before they are cast — by their card's own
                    // properties, none a choice made while casting can change (CR 601.3a).
                    R::CantCast { spells, .. } | R::CastAsThoughFlash { spells }
                        if spells.iter().any(|s| {
                            s.controller != Who::Any
                                || s.owner != Who::Any
                                || s.other
                                || s.tapped.is_some()
                                || s.attacking.is_some()
                                || s.blocking.is_some()
                                || s.mana_value_min.is_some()
                                || s.mana_value_max.is_some()
                        }) =>
                    {
                        p.push(self.slot.at(
                            "spells a rule about casting is about: card properties only".into(),
                        ))
                    }
                    R::CantCast {
                        more_than: Some(0), ..
                    } => p.push(self.slot.at("\"more than none\" each turn".into())),
                    R::ActivateAsThoughHaste { .. } if *who != card_model::Who::You => p.push(self.slot.at(
                        "activation as though with haste must be about your creatures".into(),
                    )),
                    R::CantActivate { sources, .. } => match sources {
                        card_model::Affected::All(s) => selector(s, &mut |m| p.push(self.slot.at(m))),
                        card_model::Affected::Enchanted
                            if !c.creature_types.iter().any(|t| t == "Aura") =>
                        {
                            p.push(self.slot.at("only an Aura has an enchanted creature".into()))
                        }
                        card_model::Affected::InZones { .. } => p.push(self.slot.at(
                            "activated abilities of cards in other zones: a zone list".into(),
                        )),
                        _ => {}
                    },
                    _ => {}
                }
            }
            AbilityDef::CombatRule { affected, rule } => {
                let mut inner = rule;
                while let card_model::CombatRule::Conditional { rule, .. } = inner {
                    inner = rule;
                }
                if matches!(inner,card_model::CombatRule::MustJoinAttack)
                    && !matches!(affected,card_model::Affected::All(s) if *s==card_model::Selector{
                        types:vec![CardType::Creature],controller:card_model::Who::Opponent,..Default::default()
                    }){
                    p.push(self.slot.at("a joint attack requirement must cover all creatures opponents control".into()));
                }
                if let cm::CombatRule::CantBeBlockedIfDefenderHasCounter(kind) = inner
                    && (granted || inner != rule || *affected != cm::Affected::This || !player_counter(*kind))
                {
                    p.push(self.slot.at("defending player evasion needs a player counter on a self restriction".into()));
                }
                if matches!(inner, card_model::CombatRule::ChosenAttackDirection)
                    && (granted || inner != rule
                        || entry_words.copied().map(card_model::ChoiceOf::Words) != Some(card_model::ChoiceOf::direction())
                        || !matches!(affected,card_model::Affected::All(s)
                            if *s==card_model::Selector{types:vec![CardType::Creature],..Default::default()}))
                {
                    p.push(self.slot.at("a chosen attack direction requires the linked entry choice and all creatures".into()));
                }
                if matches!(inner, card_model::CombatRule::NearestDefender{..})
                    && (!carried || !matches!(affected,card_model::Affected::All(s)
                        if *s==card_model::Selector{types:vec![CardType::Creature],..Default::default()})){
                    p.push(self.slot.at("an attack direction must be a lasting rule for all creatures".into()));
                }
                if matches!(inner,card_model::CombatRule::CantAttackPlaneswalkersOfType(_)) && (!carried || inner!=rule){
                    p.push(self.slot.at("a planeswalker type restriction needs a lasting rule for the triggering player".into()));
                }
                if matches!(inner, card_model::CombatRule::CantAttackPlayer)
                    && (!carried || *a!=card_model::player_attack_restriction()) {
                    p.push(self.slot.at("a protected player requires a lasting attack restriction".into()));
                }
                if matches!(inner, card_model::CombatRule::CantAttackPlayerOrWalkers)
                    && (!carried || *a!=card_model::highest_roll_restriction()) {
                    p.push(self.slot.at("a highest roll restriction must be granted for this combat".into()));
                }
                if matches!(inner, card_model::CombatRule::CantAttackPlayerOrPermanents)
                    && (!carried || *a != card_model::draw_attack_restriction())
                {
                    p.push(self.slot.at("a remembered defender needs a lasting attack restriction".into()));
                }
                if matches!(
                    inner,
                    card_model::CombatRule::MaxAttackers { .. }
                        | card_model::CombatRule::MaxBlockers(_)
                        | card_model::CombatRule::MaxOpponentBlockers(_)
                ) && !matches!(affected, card_model::Affected::This)
                {
                    p.push(self.slot.at(
                        "a declaration limit has no affected creature filter".into()
                    ));
                }
                // "Enchanted creature can't attack", "equipped creature can't be blocked":
                // only on something that is attached to a creature.
                if matches!(affected, card_model::Affected::Enchanted)
                    && !c
                        .creature_types
                        .iter()
                        .any(|t| t == "Aura" || t == "Equipment")
                {
                    p.push(self.slot.at(
                        "only an Aura or Equipment has an enchanted or equipped creature".into(),
                    ));
                }
            }
            AbilityDef::AdditionalCostChoice(_) | AbilityDef::OptionalCost { .. } => {
                let options = match a {
                    AbilityDef::AdditionalCostChoice(options) => {
                        if c.has_type(CardType::Land) || granted || options.len() < 2 {
                            p.push(self.slot.at(
                                "a spell needs two or more additional payment options".into()
                            ));
                        }
                        if options.iter().any(|cost|cost.forage)
                            && (!instant_or_sorcery || c.layout!=Layout::Normal || fixed.is_some() || options.len()!=2
                            || !options.iter().any(|cost|cost.only_mana() && cost.mana.as_ref().is_some_and(|m|!m.has_x() && !m.has_phyrexian()))) {
                            p.push(self.slot.at("forage as an additional choice needs a separate fixed mana option on a spell".into()));
                        }
                        options.as_slice()
                    }
                    AbilityDef::OptionalCost { kind, cost } => {
                        use card_model::OptionalCostKind;
                        if *kind == OptionalCostKind::Kicker && kicker_x {
                            let price = Cost { positive_x: false, ..cost.clone() };
                            if instant_or_sorcery || c.has_type(CardType::Land) || granted
                                || card_has_x || fixed.is_some() || !price.only_mana()
                            {
                                p.push(self.slot.at("variable kicker needs a permanent with a fixed mana cost and a mana-only additional payment".into()));
                            }
                            check_cost(&price, false, &mut |m| p.push(self.slot.at(m)));
                            return;
                        }
                        let spell = match kind {
                            OptionalCostKind::CollectEvidence => instant_or_sorcery
                                && cost.evidence().is_some_and(|n| n > 0 && *cost == Cost::collect_evidence(n))
                                && c.spell_ability().is_some_and(|body| Rules::of(body)
                                    .has(|item| matches!(item, Condition::EvidenceCollected))),
                            OptionalCostKind::Kicker => !c.has_type(CardType::Land),
                            OptionalCostKind::KickerPair(_) => false,
                            OptionalCostKind::PayForFlash => !c.has_type(CardType::Land)
                                && !c.abilities.iter().any(|a| matches!(a,
                                    AbilityDef::FlashTargetingCommander
                                    | AbilityDef::FlashTargetingControlledPermanent
                                    | AbilityDef::Offering(_)
                                ))
                                && (cost.only_mana() || (cost.tap_others.is_some()
                                    && *cost == Cost { tap_others: cost.tap_others.clone(), ..Cost::default() })),
                            OptionalCostKind::RevealOrChoose => instant_or_sorcery
                                && cost.choose_permanent.is_some()
                                && cost==&Cost{choose_permanent:cost.choose_permanent,..Cost::default()}
                                && c.abilities.iter().any(|a|matches!(a,AbilityDef::Spell(Body::Effect(Mode{
                                    effect: Effect::DealDamage{amount:cm::Amount::ChosenOrRevealedPower{..},by:cm::DamageBy::This,to:cm::TargetRef::Target(0)},..
                                }))))
                                && !c.abilities.iter().any(|a|matches!(a,AbilityDef::AlternativeCost(_)|AbilityDef::AdditionalCost(_))),
                            OptionalCostKind::Waterbend => instant_or_sorcery && cost.waterbend,
                            OptionalCostKind::Blight | OptionalCostKind::BlightAllModes => instant_or_sorcery
                                && cost.blight.is_some()
                                && cost == &Cost { blight: cost.blight, ..Cost::default() },
                            OptionalCostKind::Gift(_) => false,
                            OptionalCostKind::Casualty(n) => {
                                instant_or_sorcery && *n>0 && cost==&card_model::casualty_cost(*n)
                                    && c.abilities.iter().filter(|a|**a==card_model::casualty_trigger()).count()==1
                            }
                            OptionalCostKind::Bargain => {
                                instant_or_sorcery
                                    && cost == &card_model::bargain_cost()
                                    && c.abilities.iter().any(|a| {
                                        matches!(
                                            a,
                                            AbilityDef::Spell(Body::Effect(Mode {
                                                effect: Effect::BargainSearch { .. },
                                                ..
                                            }))
                                        ) || matches!(a, AbilityDef::Spell(body) if Rules::of(body)
                                         .has(|item| matches!(item, cm::Amount::IfBargained { .. })))
                                    })
                            }
                            OptionalCostKind::Multikicker(n)
                            | OptionalCostKind::Squad(n)
                            | OptionalCostKind::Replicate(n) => {
                                let linked = match kind {
                                    OptionalCostKind::Squad(_) => !instant_or_sorcery
                                        && c.abilities.iter().filter(|a| {
                                            matches!(a, AbilityDef::Triggered {
                                                when: Trigger::EntersSquad, ..
                                            })
                                        }).count() == 1,
                                    OptionalCostKind::Replicate(_) => {
                                        let copy = card_model::replicate_trigger();
                                        c.abilities.iter().filter(|a| **a == copy).count() == 1
                                    }
                                    _ => true,
                                };
                                *n == 0
                                    && linked
                                    && !c.has_type(CardType::Land)
                                    && cost.only_mana()
                                    && cost
                                        .mana
                                        .as_ref()
                                        .is_some_and(|m| !m.has_phyrexian() && !m.has_hybrid())
                            }
                            OptionalCostKind::Offspring => {
                                !instant_or_sorcery && !c.has_type(CardType::Land)
                            }
                            OptionalCostKind::Entwine | OptionalCostKind::Buyback => {
                                instant_or_sorcery
                            }
                        };
                        let front_flash = *kind == OptionalCostKind::PayForFlash && c.layout == Layout::Transform;
                        if granted || !spell || (c.layout != Layout::Normal && !front_flash) || back.is_some() {
                            p.push(self.slot.at(format!("invalid card type or face for {kind:?}")));
                        }
                        if kind.selects_all_modes()
                            && (!c.abilities.iter().any(|a| {
                                matches!(a,
                                AbilityDef::Spell(Body::Modal { min, max, modes, repeat: false, more: None, restriction: None, .. })
                                    if min == max && usize::from(*max) < modes.len() && u8::try_from(modes.len()).is_ok())
                            }) || c.abilities.iter().any(|a| {
                                matches!(a,
                                    AbilityDef::AlternativeCost(alt)
                                        if matches!(alt.kind, card_model::AltKind::Overload(_)|card_model::AltKind::Cleave(_)))
                            }))
                        {
                            p.push(self.slot.at(
                                "an all-modes payment requires a fixed normal choice of fewer than all modes"
                                    .into(),
                            ));
                        }
                        std::slice::from_ref(cost)
                    }
                    _ => unreachable!(),
                };
                for (i, cost) in options.iter().enumerate() {
                    if options[..i].contains(cost)
                        || cost == &Cost::default()
                        || cost
                            .mana
                            .as_ref()
                            .is_some_and(|m| m.has_x() || m.mana_value() == 0)
                        || cost.life_x
                        || cost.exile_x()
                        || cost.tap
                        || cost.sacrifice_self
                        || cost.exiles_or_returns_source()
                        || cost.discard_self
                        || cost.exile_self
                        || cost.remove_any.is_some()
                        || cost.remove_counters.is_some()
                        || cost.add_counters.is_some()
                        || cost.remove_x_counters.is_some()
                        || cost.crew.is_some()
                        || cost.saddle.is_some()
                    {
                        p.push(self.slot.at("each additional payment must be distinct, nonempty, fixed and independent of its source".into()));
                    }
                    if matches!(a, AbilityDef::OptionalCost {kind:card_model::OptionalCostKind::Waterbend,..}) {
                        check_waterbend(cost, &mut |m| p.push(self.slot.at(m)));
                    } else if matches!(a, AbilityDef::OptionalCost {kind:card_model::OptionalCostKind::RevealOrChoose,..}){
                        // Only the single typed payment checked above is supported.
                    } else if let Some(reveal) = &cost.reveal_from_hand
                        && matches!(a, AbilityDef::AdditionalCostChoice(_))
                        && reveal.count == 1
                        && !c.abilities.iter().any(|a| matches!(a,AbilityDef::AlternativeCost(_)))
                        && *cost == (Cost { reveal_from_hand: Some(reveal.clone()), ..Default::default() })
                    {
                        // D-1785. CR 118.8. The reveal is mandatory
                        // once this payment has been announced.
                        check_cost_parts(cost, false, &mut |m| p.push(self.slot.at(m)));
                    } else {
                        check_cost(cost, false, &mut |m| p.push(self.slot.at(m)));
                    }
                }
            }
            // CR 607.2i, 702.33b,f. Only a printed pair, with a
            // direct linked cast or entry trigger. Distinct prices
            // identify the chosen subset before any reductions.
            AbilityDef::KickerPair([first, second]) => {
                let fixed_mana = |m: &cm::ManaCost| {
                    !m.symbols.is_empty() && m.symbols.iter().all(|symbol| matches!(symbol,
                        cm::ManaSymbol::Colored(_) | cm::ManaSymbol::Generic(1..) | cm::ManaSymbol::Colorless))
                };
                if granted || instant_or_sorcery || c.has_type(CardType::Land)
                    || card_has_x || fixed.is_some() || choices.is_some() || optional.is_some()
                    || !fixed_mana(first) || !fixed_mana(second) || first == second
                    || !c.abilities.iter().any(|a| matches!(a, AbilityDef::Triggered{
                        when: Trigger::EntersKicker(_) | Trigger::CastThisKicker(_), ..
                    }))
                    || c.abilities.iter().enumerate().any(|(j, a)| {
                        j != i && matches!(a,
                            AbilityDef::KickerPair(_) | AbilityDef::SacrificeHalfOnCast(_)
                                | AbilityDef::AlternativeCost(_) | AbilityDef::Spell(_)
                                | AbilityDef::SacrificeNonlandDiscount
                                | AbilityDef::ExileDiscount { .. } | AbilityDef::Offering(_))
                    })
                {
                    p.push(self.slot.at(
                        "paired kickers need distinct fixed mana prices and a linked trigger on a permanent spell".into()
                    ));
                }
            }
            // CR 118.8, 601.2f. Keep a single variable quantity,
            // independent of other announcement choices.
            AbilityDef::SacrificeHalfOnCast(kind) => {
                if granted || instant_or_sorcery || c.has_type(CardType::Land)
                    || matches!(kind, CardType::Instant | CardType::Sorcery | CardType::Kindred)
                    || card_has_x || fixed.is_some() || choices.is_some() || optional.is_some()
                    || c.abilities.iter().enumerate().any(|(j, a)| {
                        j != i && matches!(a,
                            AbilityDef::SacrificeHalfOnCast(_)
                                | AbilityDef::AlternativeCost(_)
                                | AbilityDef::Spell(_)
                                | AbilityDef::SacrificeNonlandDiscount
                                | AbilityDef::ExileDiscount { .. }
                                | AbilityDef::Offering(_))
                    })
                {
                    p.push(self.slot.at(
                        "a rounded half sacrifice must be the sole printed cost addition to a permanent spell".into()
                    ));
                }
            }
            // CR 107.3a, 118.8. Exactly one variable additional
            // payment on a spell with a fixed mana cost.
            AbilityDef::AdditionalCost(cost) if cost.waterbend => {
                if !instant_or_sorcery || granted || optional.is_some() || choices.is_some()
                    || c.mana_cost.as_ref().is_none_or(|m|m.has_x())
                    || *cost != (Cost{waterbend:true,mana:Some(card_model::ManaCost{symbols:vec![card_model::ManaSymbol::X]}),..Cost::default()})
                {
                    p.push(self.slot.at("a spell can waterbend X only as a separate additional payment".into()));
                }
            }
            AbilityDef::AdditionalCost(cost) => {
                if cost.choice_x.is_some() && (!instant_or_sorcery || optional.is_some() ||
                    choices.is_some() || c.mana_cost.as_ref().is_some_and(|m|m.has_x()) ||
                    !matches!(cost.choice_x.as_deref(),Some(card_model::ActivationChoice::Sacrifice(_)|card_model::ActivationChoice::BlightUpToToughness))){
                    p.push(self.slot.at("variable sacrifice or blight requires an instant or sorcery with a fixed price".into()));
                }
                if cost.mana.is_some()
                    || cost.tap
                    || cost.sacrifice_self
                    || cost.exiles_or_returns_source()
                    || cost.discard_self
                    || cost.exile_self
                    || cost.remove_any.is_some()
                    || cost.remove_counters.is_some()
                    || cost.add_counters.is_some()
                    || cost.remove_x_counters.is_some()
                {
                    p.push(self.slot.at(
                        "an additional cost can't include mana, tap or move its own source, or change its counters".into(),
                    ));
                }
                if cost.sacrifice.is_none()
                    && cost.choice_x.is_none()
                    && cost.discard.is_none()
                    && cost.life == 0
                    && !cost.life_x
                    && cost.reveal_from_hand.is_none()
                    && cost.exile_from_hand.is_none()
                    && cost.exile_from_graveyard.is_none()
                    && cost.exile_permanents.is_none()
                    && cost.behold_exile.is_none()
                    && cost.return_to_hand.is_none()
                    && cost.tap_others.is_none()
                {
                    p.push(self.slot.at("an additional cost of nothing".into()));
                }
                if c.has_type(CardType::Land) {
                    p.push(self.slot.at("lands aren't cast: no additional cost".into()));
                }
                // A variable sacrifice uses the same selection as an
                // activation. The spell-specific checks above bar tap,
                // separate mana, and other kinds of variable selection.
                check_cost_parts(cost, cost.choice_x.is_some(), &mut |m| p.push(self.slot.at(m)));
            }
            AbilityDef::AlternativeCost(alt) => {
                use card_model::AltKind;
                // CR 118.9: paid rather than the mana cost; it doesn't name the card in a
                // zone, and isn't `{T}` (D-072).
                let cost = &alt.cost;
                if cost.opponent_gains_life > 0
                    && (!matches!(alt.kind, AltKind::Rather)
                        || cost.opponent_gains_life > i32::MAX as u32
                        || *cost != (Cost { opponent_gains_life: cost.opponent_gains_life, ..Cost::default() }))
                {
                    p.push(self.slot.at("an opponent gains life only for a fixed independent alternative cost".into()));
                }
                if cost.remove_any.is_some()
                    || cost.tap
                    || cost.sacrifice_self
                    || cost.exiles_or_returns_source()
                    || cost.discard_self
                    || cost.exile_self
                    || cost.life_x
                {
                    p.push(self.slot.at(
                        "an alternative cost doesn't tap or move its own card".into()
                    ));
                }
                // D-1776. The alternative cost shares the spell's X.
                if cost.exile_x() && (granted || !matches!(alt.kind, AltKind::Flashback)
                    || alt.own_mana || alt.only_if.is_some()
                    || c.mana_cost.as_ref().is_none_or(|m| !m.has_x())
                    || cost.mana.as_ref().is_some_and(|m| m.has_x())
                    || *cost != (Cost { mana: cost.mana.clone(), exile_from_graveyard: cost.exile_from_graveyard.clone(), ..Cost::default() }))
                {
                    p.push(self.slot.at("exiling X cards as an alternative price requires printed flashback on an X spell".into()));
                }
                // D-2124. A graveyard grant uses the recipient's
                // price. The grantor itself is never cast for it.
                if c.has_type(CardType::Land) && !matches!(alt.kind, AltKind::WithoutManaCost(_) | AltKind::ExileChoice(_) | AltKind::FixedSpellPrice | AltKind::PermanentEnergyPrice)
                    && !(granted && alt.own_mana && matches!(alt.kind,AltKind::Escape{..})) {
                    p.push(self.slot.at("lands aren't cast: no alternative cost".into()));
                }
                for payment in additional {
                    match cost.with(payment) {
                        None => p.push(self.slot.at(
                            "an alternative cost that chooses what the additional cost chooses"
                                .into(),
                        )),
                        // Check the additional payments after handling the
                        // alternative's independent life gain above.
                        Some(all) => check_cost(
                            &Cost { waterbend: false, opponent_gains_life: 0, ..all },
                            false,
                            &mut |m| p.push(self.slot.at(m)),
                        ),
                    }
                }
                match &alt.kind {
                    AltKind::WithoutManaCost(from)
                        if *cost != Cost::default()
                            || alt.only_if.is_some()
                            || alt.own_mana
                            || match from {
                                card_model::FreeCast::NextCreature([a,b]) => !carried || a==b
                                    || lasting.iter().filter(|&&r|r==i).count()!=1
                                    || !c.abilities.iter().any(|a| matches!(a,
                                        AbilityDef::Triggered {body:Body::Effect(m),..}
                                        | AbilityDef::Spell(Body::Effect(m))
                                        | AbilityDef::Activated {body:Body::Effect(m),..}
                                        if m.targets.is_empty() && m.groups.is_empty()
                                        && matches!(&m.effect,Effect::Lasting{abilities,about:None,
                                            until_end_of_turn:true,while_source:false,until_your_next_turn:false,
                                            until_your_turn_begins:false,until_your_next_end_step:false}
                                            if matches!(abilities.as_slice(),[id] if usize::from(*id)==i)))),
                                card_model::FreeCast::Hand if carried => lasting.iter().filter(|&&r|r==i).count()!=1
                                    || !c.abilities.iter().any(|a|coin_hand_price(a,i)),
                                card_model::FreeCast::Hand | card_model::FreeCast::Subtype(_) | card_model::FreeCast::CreatureSubtype(_) => granted || instant_or_sorcery,
                                card_model::FreeCast::Exile { .. } | card_model::FreeCast::ExileInstantSorcery
                                | card_model::FreeCast::ExileArtifactSubtype(_)
                                | card_model::FreeCast::ExileOwnedOrLesser => !carried,
                            } =>
                    {
                        p.push(self.slot.at("free casting needs an unconditional hand or subtype price or an effect covering specific exiled cards".into()));
                    }
                    AltKind::ResolvingLife if !granted || carried || !resolving_prices.contains(&i)
                        || alt.only_if.is_some() || alt.own_mana || *cost != Cost::default() => {
                        p.push(self.slot.at("an immediate life cost belongs only to its resolving instruction".into()));
                    }
                    AltKind::ExileChoice(choice) if !carried||!(match choice {
                        card_model::ExileChoice::SpellType(_)=>by_type.contains(&i),
                        card_model::ExileChoice::LinkedSpell=>linked_prices.contains(&i),
                        card_model::ExileChoice::LinkedCard=>crate::validation::links::private_linked_price(c)==Some(i),
                        _=>exile_choices.contains(&i),
                    })||lasting.iter().filter(|&&id|id==i).count()!=1||alt.only_if.is_some()||alt.own_mana||*cost!=Cost::default()=> {
                        p.push(self.slot.at("one play among exiled cards needs a separate lasting permission".into()));
                    }
                    AltKind::PermanentEnergyPrice if granted || instant_or_sorcery || alt.only_if.is_some() || alt.own_mana
                        || cost.energy == 0 || *cost != (Cost { energy: cost.energy, ..Cost::default() }) => {
                        p.push(self.slot.at("a permanent spell's energy price needs a fixed energy cost from a battlefield source".into()));
                    }
                    AltKind::FixedSpellPrice if granted && (carried || !resolving_prices.contains(&i)) || instant_or_sorcery || alt.only_if.is_some() || alt.own_mana
                        || !cost.only_mana() || cost.mana.as_ref().is_none_or(|m| m.mana_value()==0 || m.has_x() || m.has_hybrid() || m.has_phyrexian()) => {
                        p.push(self.slot.at("a battlefield spell price needs a fixed mana cost".into()));
                    }
                    AltKind::LimitedPrice(_) if granted || instant_or_sorcery || alt.only_if.is_some() || alt.own_mana || *cost!=Cost::default() => {
                        p.push(self.slot.at("a limited price is granted by a battlefield permanent".into()));
                    }
                    AltKind::LinkedExileLife
                        if granted
                            || instant_or_sorcery
                            || alt.only_if.is_some()
                            || alt.own_mana
                            || *cost != Cost::default()
                            || c.abilities
                                .iter()
                                .filter(|a| {
                                    matches!(
                                        a,
                                        AbilityDef::Replacement {
                                            replaces: Replaces::UncontrolledOpponentCardToGraveyard,
                                            with: ReplaceWith::LinkedExile
                                        }
                                    )
                                })
                                .count()
                                != 1 =>
                    {
                        p.push(self.slot.at("playing linked cards for life requires one replacement exiling those cards".into()));
                    }
                    AltKind::LibraryTopLife
                        if (!carried && (granted || instant_or_sorcery || !c.abilities.iter().any(looks_at_top)))
                            || alt.only_if.is_some()
                            || alt.own_mana
                            || *cost != Cost::default() =>
                    {
                        p.push(self.slot.at("playing the top card for life needs unconditional access to its top card".into()));
                    }
                    AltKind::GraveyardExile{others} if *others==0 || granted || alt.own_mana || alt.only_if.is_some()
                        || !cost.only_mana() || cost.mana.as_ref().is_none_or(card_model::ManaCost::has_x)=>{
                        p.push(self.slot.at("a printed graveyard exile price needs fixed mana and a positive number of other cards".into()));
                    }
                    AltKind::Escape { others }
                        if *others == 0
                            || (alt.own_mana != granted)
                            || alt.only_if.is_some()
                            || if alt.own_mana {
                                *cost != Cost::default()
                            } else {
                                !cost.only_mana()
                            } =>
                    {
                        p.push(self.slot.at(
                            "escape needs a mana price and a positive number of other cards".into(),
                        ));
                    }
                    AltKind::Harmonize
                        if !instant_or_sorcery
                            || !cost.mana.as_ref().is_some_and(|m| {
                                !m.symbols.is_empty()
                                    && m.has_x()
                                        == c.mana_cost
                                            .as_ref()
                                            .is_some_and(card_model::ManaCost::has_x)
                            })
                            || granted
                            || alt.own_mana
                            || alt.only_if.is_some()
                            || !cost.only_mana()
                            || !matches!(c.spell_ability(), Some(card_model::Body::Effect(_)))
                            || c.abilities.iter().any(|a| {
                                matches!(
                                    a,
                                    AbilityDef::TargetReduction { .. }
                                        | AbilityDef::OptionalCost { .. }
                                )
                            }) =>
                    {
                        p.push(self.slot.at("harmonize needs a mana price on a nonmodal instant or sorcery without target discounts or optional costs".into()));
                    }
                    AltKind::Impending{time}
                        if granted || c.layout!=Layout::Normal || back.is_some()
                            || !c.has_type(CardType::Creature) || !c.has_type(CardType::Enchantment)
                            || alt.own_mana || alt.only_if.is_some() || !cost.only_mana()
                            || *time==0 || cost.mana.as_ref().is_none_or(|m|m.symbols.is_empty()||m.has_x())
                            || !card_model::impending(*time).iter().all(|ability|c.abilities.contains(ability))
                            || c.abilities.iter().filter(|a| matches!(a,AbilityDef::AlternativeCost(card_model::AltCost{kind:AltKind::Impending{..},..}))).count()!=1=>
                            p.push(self.slot.at("impending needs an enchantment creature, a fixed mana cost, and its three linked abilities".into())),
                    AltKind::Mutate if granted || alt.own_mana || alt.only_if.is_some() || !cost.only_mana()
                        || cost.mana.as_ref().is_none_or(|m| m.has_x() || m.symbols.is_empty())
                        || !c.has_type(CardType::Creature) || c.enchant().is_some() || instant_or_sorcery => {
                        p.push(self.slot.at("mutate requires a fixed mana price on a creature spell".into()));
                    }
                    AltKind::Bestow { enchant }
                        if granted
                            || alt.own_mana
                            || alt.only_if.is_some()
                            || !cost.only_mana()
                            || !c.has_type(CardType::Creature)
                            || !c.has_type(CardType::Enchantment)
                            || c.enchant().is_some()
                            || instant_or_sorcery
                            || c.granted.get(usize::from(*enchant))
                                != Some(&AbilityDef::Enchant(TargetFilter::Creature))
                            || cost.mana.as_ref().is_none_or(|m| {
                                m.symbols.is_empty()
                                    || m.has_x()
                                        != c.mana_cost
                                            .as_ref()
                                            .is_some_and(card_model::ManaCost::has_x)
                            }) =>
                    {
                        p.push(self.slot.at("bestow needs a printed mana price on an enchantment creature and a linked enchant creature ability".into()));
                    }
                    AltKind::Mayhem
                        if alt.only_if.is_some() || alt.own_mana != granted
                            || if granted {
                                *cost != Cost::default()
                            } else {
                                c.has_type(CardType::Land) || !cost.only_mana()
                                    || cost.mana.as_ref().is_none_or(|m| m.symbols.is_empty())
                            } =>
                    {
                        p.push(self.slot.at("mayhem needs a printed mana price on a spell or a grant using the recipient's mana cost".into()));
                    }
                    AltKind::GrantedBlitz{..} => {
                        if !granted || !alt.own_mana || alt.only_if.is_some() || *cost!=Cost::default()
                            || !c.abilities.iter().any(|a|a.stack_price_grant(c).is_some_and(|j|usize::from(j)==i)) {
                            p.push(self.slot.at("a blitz grant requires a creature spell's own mana price and a matching stack ability".into()));
                        }
                    }
                    AltKind::Emerge(quality) if granted => {
                        if !alt.own_mana || *quality!=CardType::Creature || alt.only_if.is_some()
                            || *cost!=Cost::default()
                            || !c.abilities.iter().any(|a|a.stack_price_grant(c).is_some_and(|j|usize::from(j)==i)) {
                            p.push(self.slot.at("a grant of emerge requires a creature spell's own mana price".into()));
                        }
                    }
                    AltKind::Emerge(quality) => {
                        if granted || alt.own_mana || alt.only_if.is_some() || c.layout!=Layout::Normal
                            || !matches!(quality,CardType::Creature|CardType::Artifact)
                            || !c.has_type(CardType::Creature) || !cost.only_mana()
                            || c.mana_cost.as_ref().is_none_or(|m|m.has_x())
                            || cost.mana.as_ref().is_none_or(|m|m.has_x() || m.has_phyrexian() || m.has_hybrid() || m.symbols.is_empty())
                            || c.abilities.iter().filter(|a| matches!(a, AbilityDef::AlternativeCost(_))).count()!=1
                            || c.abilities.iter().any(|a| !matches!(a, AbilityDef::AlternativeCost(_) | AbilityDef::Triggered{..} | AbilityDef::Static{..}
                            | AbilityDef::Activated{..} | AbilityDef::Mana{..} | AbilityDef::Replacement{..})) {
                            p.push(self.slot.at("emerge needs a printed fixed mana price and a single sacrifice on a creature spell".into()));
                        }
                    }
                    AltKind::WebSlinging | AltKind::Sneak =>{
                        let payment = match alt.kind {
                            AltKind::Sneak => Cost::return_unblocked_creature(),
                            _ => Cost::return_tapped_creature(),
                        };
                        let valid_grant = match alt.kind {
                            AltKind::WebSlinging => c.abilities.iter().any(|a|a.stack_price_grant(c).is_some_and(|j|usize::from(j)==i)),
                            _ => graveyard_sneak==Some(i),
                        };
                        if (granted && !valid_grant) || alt.own_mana || alt.only_if.is_some()
                        || cost.mana.as_ref().is_none_or(|m|m.has_x()||m.symbols.is_empty())
                        || *cost!=(Cost{mana:cost.mana.clone(),return_to_hand:Some(payment),..Cost::default()}) {
                            p.push(self.slot.at("web-slinging or sneak requires a printed mana price and the appropriate creature return".into()));
                        }
                    }
                    AltKind::Prowl(grant) if granted || alt.own_mana || alt.only_if.is_some() || !cost.only_mana()
                        || cost.mana.as_ref().is_none_or(|m| m.has_x() || m.symbols.is_empty())
                        || match grant {
                            Some(_) => instant_or_sorcery,
                            None => !c.has_type(CardType::Creature) && !c.has_type(CardType::Kindred),
                        } => {
                            p.push(self.slot.at("prowl requires a fixed mana price on a creature or kindred spell, or a battlefield subtype grant".into()));
                        }
                    AltKind::Freerunning => {
                        let fixed = cost.only_mana() && cost.mana.as_ref().is_some_and(|m| !m.has_x() && !m.symbols.is_empty());
                        let returns_one = cost.return_to_hand.as_ref().is_some_and(|r|r.count==1)
                            && *cost == Cost { return_to_hand: cost.return_to_hand.clone(), ..Cost::default() };
                        let supported = if granted {
                            fixed && c.abilities.iter().any(|a|a.stack_price_grant(c).is_some_and(|j|usize::from(j)==i))
                        } else {
                            fixed || returns_one
                        };
                        if !supported || alt.own_mana || alt.only_if.is_some() {
                            p.push(self.slot.at("freerunning needs a fixed mana price on a spell or subtype grant, or a printed return payment".into()));
                        }
                    }
                    AltKind::Spectacle
                        if granted
                            || alt.own_mana
                            || alt.only_if.is_some()
                            || !cost.only_mana() =>
                    {
                        p.push(self.slot.at("spectacle requires a printed mana price".into()));
                    }
                    AltKind::Cleave(body)=>{
                        if granted || !instant_or_sorcery || alt.only_if.is_some() || alt.own_mana || !cost.only_mana()
                            || card_has_x || cost.mana.as_ref().is_none_or(|m|m.symbols.is_empty())
                            || !matches!(body,Body::Effect(_))
                            || !matches!(c.spell_ability(),Some(b @ Body::Effect(_)) if b!=body)
                            || c.abilities.iter().filter(|a|matches!(a,AbilityDef::AlternativeCost(card_model::AltCost{kind:AltKind::Cleave(_),..}))).count()!=1
                        {
                            p.push(self.slot.at("cleave needs a mana price and two distinct nonmodal spell instructions".into()));
                        }
                        check_body(body,cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x),BodySource::Spell,&mut |m|p.push(self.slot.at(m)));
                    }
                    AltKind::CommanderReducedFlashback if granted || alt.own_mana || alt.only_if.is_some() || !instant_or_sorcery
                        || card_has_x || !cost.only_mana() || cost.mana.as_ref().is_none_or(|m|m.symbols.is_empty()||m.has_x()) => {
                        p.push(self.slot.at("a commander reduction needs a printed fixed flashback price on an instant or sorcery".into()))
                    }
                    AltKind::Flashback | AltKind::Overload(_)
                        if !instant_or_sorcery && !granted =>
                    {
                        p.push(self.slot.at(
                            "flashback and overload are on instants and sorceries".into()
                        ))
                    }
                    AltKind::Dash { .. } if instant_or_sorcery || granted => {
                        p.push(self.slot.at("dash is printed on permanent cards".into()))
                    }
                    AltKind::Blitz { .. } if granted || !c.has_type(CardType::Creature)
                        || c.has_type(CardType::Land) || alt.own_mana || alt.only_if.is_some()
                        || !cost.only_mana()
                        || cost.mana.as_ref().is_none_or(|m|m.symbols.is_empty()||m.has_x()) => {
                        p.push(self.slot.at("blitz requires a printed fixed mana price on a creature spell".into()))
                    }
                    AltKind::Foretell | AltKind::Disturb | AltKind::MoreThanMeetsTheEye => {
                        let layout_ok = match &alt.kind {
                            AltKind::Foretell => c.layout == Layout::Normal,
                            AltKind::Disturb | AltKind::MoreThanMeetsTheEye => {
                                c.layout == Layout::Transform
                                    && c.faces.first().is_some_and(|f| !f.has_type(CardType::Land))
                            }
                            _ => unreachable!(),
                        };
                        let copies = c
                            .abilities
                            .iter()
                            .filter(
                                |a| matches!(a,AbilityDef::AlternativeCost(x) if x.kind==alt.kind),
                            )
                            .count();
                        if granted
                            || !layout_ok
                            || back.is_some()
                            || copies != 1
                            || cost
                                .mana
                                .as_ref()
                                .is_none_or(|m| m.symbols.is_empty() || m.has_x())
                            || alt.own_mana
                            || alt.only_if.is_some()
                            || *cost
                                != (Cost {
                                    mana: cost.mana.clone(),
                                    ..Cost::default()
                                })
                        {
                            p.push(self.slot.at(format!(
                                "{:?} needs the correct front face and a fixed mana cost",
                                alt.kind
                            )));
                        }
                    }
                    AltKind::Plot { mana }
                        if granted
                            || c.layout != Layout::Normal
                            || back.is_some()
                            || mana.symbols.is_empty()
                            || mana.has_x()
                            || alt.own_mana
                            || alt.only_if.is_some()
                            || *cost != Cost::default()
                            || c.abilities
                                .iter()
                                .filter(|a| {
                                    matches!(
                                        a,
                                        AbilityDef::AlternativeCost(card_model::AltCost {
                                            kind: AltKind::Plot { .. },
                                            ..
                                        })
                                    )
                                })
                                .count()
                                != 1 =>
                    {
                        p.push(self.slot.at(
                            "plot needs one nonland face and a fixed mana cost".into()
                        ))
                    }
                    AltKind::ReducedMiracle{trigger,reduction} if !granted || *reduction==0
                        || !alt.own_mana || alt.only_if.is_some() || *cost!=Cost::default()
                        || usize::from(*trigger)!=i+1
                        || c.granted.get(usize::from(*trigger))!=Some(&card_model::miracle_trigger())
                        || !c.abilities.iter().any(|a| a.hand_miracle_grant().is_some_and(|(_,index)|usize::from(index)==i))
                        =>p.push(self.slot.at("granted miracle requires its hand grant, generic reduction and reveal trigger".into())),
                    AltKind::Miracle{trigger} if granted => {
                        if alt.own_mana || alt.only_if.is_some()
                            || cost.mana.as_ref().is_none_or(|mana|mana.symbols.is_empty() || mana.has_x())
                            || *cost!=(Cost{mana:cost.mana.clone(),..Cost::default()})
                            || usize::from(*trigger)!=i+1
                            || c.granted.get(usize::from(*trigger))!=Some(&card_model::miracle_trigger())
                            || !c.abilities.iter().any(|a|a.fixed_miracle_grant().is_some_and(|(_,index)|usize::from(index)==i))
                        {
                            p.push(self.slot.at("fixed miracle requires its matching hand grant and linked reveal trigger".into()));
                        }
                    }
                    AltKind::Miracle{trigger} if c.layout!=Layout::Normal
                        || back.is_some() || alt.own_mana || alt.only_if.is_some()
                        || cost.mana.as_ref().is_none_or(|mana|mana.symbols.is_empty()
                            || mana.has_x() && (!instant_or_sorcery
                                || !c.mana_cost.as_ref().is_some_and(card_model::ManaCost::has_x)))
                        || *cost!=(Cost{mana:cost.mana.clone(),..Cost::default()})
                        || c.granted.get(usize::from(*trigger))!=Some(&card_model::miracle_trigger())
                        || c.abilities.iter().filter_map(AbilityDef::miracle_trigger_index).count()!=1
                        =>p.push(self.slot.at("miracle needs one face, a mana payment with any X bound by the spell and its reveal trigger".into())),
                    AltKind::Madness { trigger }
                        if granted
                            || c.layout != Layout::Normal
                            || back.is_some()
                            || alt.own_mana
                            || alt.only_if.is_some()
                            || cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
                            || c.granted.get(usize::from(*trigger))
                                != Some(&card_model::madness_trigger())
                            || c.abilities
                                .iter()
                                .filter_map(AbilityDef::madness_trigger_index)
                                .count()
                                != 1 =>
                    {
                        p.push(self.slot.at(
                            "madness needs one face, one fixed cost and its exile trigger".into(),
                        ))
                    }
                    AltKind::Warp { .. }
                        if (granted && (!c.abilities.iter().any(|a| a.hand_warp_grant()==Some(i as u16))
                                    || !cost.only_mana()
                                    || cost.mana.is_none()))
                            || instant_or_sorcery
                            || c.layout != Layout::Normal
                            || back.is_some()
                            || alt.own_mana
                            || alt.only_if.is_some()
                            || cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
                                && (granted || !cost.only_mana() || !c.mana_cost.as_ref().is_some_and(card_model::ManaCost::has_x)) =>
                    {
                        p.push(self.slot.at(
                            "warp needs one permanent face and any variable price must be printed mana with X bound by the spell"
                                .into(),
                        ))
                    }
                    AltKind::Evoke if granted && (!c.abilities.iter().any(|a|
                            a.hand_evoke_grant().is_some_and(|(_,index)|usize::from(index) == i))
                        || !cost.only_mana()
                        || cost.mana.as_ref().is_none_or(|m| m.symbols.is_empty() || m.has_x())
                        || alt.own_mana || alt.only_if.is_some()
                        || i >= usize::from(u16::MAX)
                        || c.granted.get(i+1) != Some(&card_model::evoke_trigger())) => {
                        p.push(self.slot.at("granted evoke requires its hand grant, fixed price and entry trigger".into()))
                    }
                    AltKind::Evoke if instant_or_sorcery => {
                        p.push(self.slot.at("evoke is on permanent cards".into()))
                    }
                    _ => {}
                }
                if let AltKind::Overload(body) = &alt.kind {
                    if body.restriction().is_some() {
                        p.push(self.slot.at("an overloaded spell has no ability mode history".into()));
                    }
                    if body.modes().iter().any(|m| !m.targets.is_empty()) {
                        p.push(self.slot.at("an overloaded spell has no targets (CR 702.96b)".into()));
                    }
                    check_body(body, card_has_x, BodySource::Other, &mut |m| p.push(self.slot.at(m)));
                }
            }
            AbilityDef::Triggered { body, when, .. } => {
                // CR 603.2h. One optional action, with no nested may.
                // A single targeted cast consumes the action at 601.2i.
                if rules.has(|item|matches!(item,cm::Trigger::UntilActionTaken(..))) {
                    let recast = a.recast_exile().is_some();
                    let mill_reward = matches!(when, Trigger::UntilActionTaken(e)
                        if matches!(e.as_ref(), Trigger::Milled { group: card_model::MillGroup::Batch, .. }));
                    // D-1132. One optional sequence shared among all
                    // players dealt combat damage during this turn.
                    let combat_reward = matches!(when,Trigger::UntilActionTaken(e)
                        if matches!(e.as_ref(),Trigger::Damage{
                            to:card_model::DamageTo::Player(_),combat:Some(true),
                            per:card_model::DamagePer::Recipient,..}));
                    let color_reward = matches!(when, Trigger::UntilActionTaken(e)
                        if matches!(e.as_ref(), Trigger::Cast { copies:false, .. }))
                        && matches!(body,Body::Effect(m) if matches!(&m.effect,Effect::May(e)
                            if matches!(e.as_ref(), Effect::GainLife {who:PlayerRef::You, amount:Amount::TriggeringSpellColors})));
                    // D-2195. The spell supplies the exact value at
                    // both legal-target checks, before the optional return.
                    let cast_return = matches!(when, Trigger::UntilActionTaken(event)
                        if matches!(event.as_ref(), Trigger::Cast { copies:false, .. }))
                        && matches!(body, Body::Effect(m) if m.groups.is_empty()
                            && matches!(m.targets.as_slice(),
                                [TargetFilter::CardInGraveyard { cards, whose: Who::You }]
                                    if matches!(cards.mana_value_test.as_deref(),
                                        Some(card_model::ManaValueTest::Exactly(Amount::TriggeringSpellManaValue))))
                            && matches!(&m.effect, Effect::May(e)
                                if matches!(e.as_ref(), Effect::ReturnToHand { what: ObjRef::Target(0) })));
                    // D-1237. One optional targeted return. The choice
                    // consumes the allowance after the target recheck.
                    let return_reward = cast_return || a.once_death_return() || matches!(when, Trigger::UntilActionTaken(e)
                        if matches!(e.as_ref(), Trigger::Sacrifices { .. }))
                        && matches!(body, Body::Effect(m) if m.groups.is_empty()
                            && matches!(m.targets.as_slice(), [TargetFilter::CardInGraveyard { whose: Who::You, .. }])
                            && matches!(&m.effect, Effect::May(e)
                                if matches!(e.as_ref(),
                                    Effect::PutInto { what: ObjRef::Target(0),
                                        to: card_model::CardDest::Battlefield { .. }, .. }
                                    | Effect::ReturnToBattlefield { what: ObjRef::Target(0) })));
                    let library_reward = matches!(when,Trigger::UntilActionTaken(e)
                        if matches!(e.as_ref(),Trigger::Any(pair) if matches!(pair.as_slice(),[Trigger::Scry,Trigger::Surveil])))
                        && matches!(body,Body::Effect(m) if m.targets.is_empty() && m.groups.is_empty()
                            && matches!(m.effect,Effect::LibraryCast(card_model::LibraryCast::LookTop)));
                    // D-1559. Each qualifying source deals its own
                    // damage. Only the optional copy is limited.
                    let copy_reward = matches!(when,Trigger::UntilActionTaken(e)
                        if matches!(e.as_ref(),Trigger::Damage{
                            by:Some(_), to:card_model::DamageTo::Player(_),
                            combat:Some(true),per:card_model::DamagePer::Each}))
                        && matches!(body,Body::Effect(m) if matches!(&m.effect, Effect::May(e)
                            if matches!(e.as_ref(), Effect::CopyPermanent{
                                what:card_model::CopyWhat::Choose(_), ..})));
                    // D-2016. The trigger fixes one recipient and its
                    // damage amount. Choose the damage target before
                    // deciding whether to carry out the action.
                    let retaliation = matches!(when, Trigger::UntilActionTaken(e)
                        if matches!(e.as_ref(), Trigger::Damage {
                            to: card_model::DamageTo::Permanent(_),
                            per: card_model::DamagePer::Recipient, ..
                        })) && matches!(body, Body::Effect(m) if m.targets == [TargetFilter::AnyTarget]
                            && m.groups.is_empty() && matches!(&m.effect, Effect::May(e)
                                if matches!(e.as_ref(), Effect::DealDamage {
                                    by:card_model::DamageBy::This,
                                    to:TargetRef::Target(0),
                                    amount:Amount::TriggeringAmount,
                                })));
                    let life_token = a.once_life_token();
                    let spell_copy = haste_copy || once_nonlegendary_copy(when,body);
                    let valid_event = spell_copy || retaliation || life_token || copy_reward || library_reward || return_reward || recast || mill_reward || combat_reward || color_reward || matches!(when, Trigger::UntilActionTaken(e)
                        if matches!(e.as_ref(), Trigger::CountersPlaced { .. }
                            | Trigger::Enters(_) | Trigger::GainsLife(_) | Trigger::UnplayedLandGroup(_)));
                    // D-2189. A single entrant supplies the subject,
                    // including its last known controller if absent.
                    let entry_connive=matches!(when, Trigger::UntilActionTaken(event)
                        if matches!(event.as_ref(),Trigger::Enters(card_model::ObjFilter::Matching(filter))
                            if filter.controller==Who::You && filter.other))
                        && matches!(body,Body::Effect(m) if m.targets.is_empty() && m.groups.is_empty()
                            && matches!(&m.effect,Effect::May(effect) if matches!(effect.as_ref(),Effect::Connive{
                                what:ObjRef::Triggering,count:Amount::Fixed(1)
                            })));
                    let valid_body = spell_copy || entry_connive || retaliation || life_token || library_reward || return_reward || recast || matches!(body, Body::Effect(m)
                        if m.targets.is_empty() && m.groups.is_empty()
                        && matches!(&m.effect, Effect::May(e)
                            if matches!(e.as_ref(), Effect::Draw {..} | Effect::GainLife {..}
                                | Effect::Discover(_) | Effect::CopyPermanent {..} | Effect::PutCountersAll {..})
                                || (combat_reward && matches!(e.as_ref(),Effect::Seq(seq)
                                    if matches!(seq.as_slice(),[Effect::Draw{who:PlayerRef::You,amount:Amount::Fixed(1)},Effect::Proliferate])))
                                || (mill_reward && matches!(e.as_ref(), Effect::CreateToken {
                                    who: PlayerRef::You, count: Amount::TriggeringAmount, .. }))
                                || matches!(e.as_ref(),Effect::ChooseCards{
                                    who:PlayerRef::You,by:card_model::Picker::Owner,from:card_model::CardZone::Library,
                                    count:Amount::Fixed(1),to:card_model::CardDest::Battlefield{tapped:true},
                                    optional:false,shuffle:true,from_all:false,search_also,..}
                                    if search_also.is_empty() && matches!(when,Trigger::UntilActionTaken(t) if matches!(t.as_ref(),Trigger::UnplayedLandGroup(_))))));
                    if granted
                        || !valid_event
                        || !valid_body
                        || !matches!(
                            a,
                            AbilityDef::Triggered {
                                intervening_if: None,
                                once_each_turn: false,
                                ..
                            }
                        )
                    {
                        p.push(self.slot.at("unsupported once-per-turn optional action".into()));
                    }
                }
                if when.events().contains(&&Trigger::UnlockThisDoor)
                    && (back != Some(Layout::Split) || !c.room_door() || granted)
                {
                    p.push(self.slot.at("unlocking this door requires a printed Room half".into()));
                }
                if when.events().iter().any(|t| matches!(t, Trigger::TimeRemovedInExile{..}))
                    && (granted || !matches!(a,AbilityDef::Triggered {
                        when: Trigger::TimeRemovedInExile{..},
                        intervening_if: None,
                        once_each_turn:false, ..
                    }))
                {
                    p.push(self.slot.at("time removal in exile requires one printed unconditional event".into()));
                }
                if *when == Trigger::BecomesPlotted
                    && (granted
                        || !matches!(
                            a,
                            AbilityDef::Triggered {
                                intervening_if: None,
                                once_each_turn: false,
                                ..
                            }
                        ))
                {
                    p.push(self.slot.at("only an unconditional printed plot trigger".into()));
                }
                // D-1274. The grant lives in the source's granted list.
                if let Body::Effect(card_model::Mode {
                    targets, groups,
                    effect: Effect::CopySpell { haste_and_sacrifice: Some(index), what,
                        count, except, new_targets, copier, uncopyable },
                }) = body
                    && (!targets.is_empty()
                        || !groups.is_empty()
                        || *what != card_model::ObjRef::Triggering
                        || *count != Amount::Fixed(1)
                        || !except.is_empty()
                        || !*new_targets
                        || copier.is_some()
                        || *uncopyable
                        || c.granted.get(usize::from(*index)) != Some(&card_model::sacrifice_self_each_end_step()))
                {
                    p.push(self.slot.at("a permanent copy grant needs one untargeted copy and its end-step sacrifice".into()));
                }
                if when.events().contains(&&Trigger::CastPermanentWithX) && !matches!(body,
                    Body::Effect(card_model::Mode{targets,groups,effect:Effect::DoubleSpellX}) if targets.is_empty() && groups.is_empty()){
                    p.push(self.slot.at("doubling X requires an untargeted permanent spell trigger".into()));
                }
                // D-1477. Only a linked cost supplies the payment count.
                if when.events().contains(&&Trigger::CastThisReplicate)
                    && (a != &card_model::replicate_trigger()
                        || !c.abilities.iter().any(|ability| if granted {
                            ability.replicate_grant().is_some_and(|(_,index)|usize::from(index)==i)
                        } else {
                            matches!(ability, AbilityDef::OptionalCost {
                                kind: card_model::OptionalCostKind::Replicate(0), ..
                            })
                        }))
                {
                    p.push(self.slot.at("replicate needs its own linked payment count and retargetable copies".into()));
                }
                if granted && when.events().contains(&&Trigger::EntersOffspring)
                    && (a != &cm::offspring_trigger()
                        || c.abilities.iter().filter(|other| other.offspring_grant(i as u16).is_some()).count()!=1) {
                    p.push(self.slot.at("granted offspring must be linked to one additional price".into()));
                }
                // CR 702.153b. Each casualty trigger must be paired
                // with its own printed cost or matching stack grant.
                if when.events().contains(&&Trigger::CastThisCasualty)
                    && (a!=&card_model::casualty_trigger() || !c.abilities.iter().any(|ability| if granted {
                        ability.casualty_grant(c).map(usize::from)==Some(i)
                    } else {
                        matches!(ability,AbilityDef::OptionalCost{kind:card_model::OptionalCostKind::Casualty(1..),..})
                    })) {
                    p.push(self.slot.at("a casualty trigger requires its own matching spell cost and one retargetable copy".into()));
                }
                if when.events().contains(&&Trigger::CastThisSacrificed) {
                    let from_creatures=matches!(fixed.and_then(|v|v.choice_x.as_deref()),
                        Some(card_model::ActivationChoice::Sacrifice(what)) if *what == [card_model::Selector {
                            types: vec![CardType::Creature], ..Default::default()
                        }]);
                    let copies=matches!(body, Body::Effect(card_model::Mode{
                        targets,groups,effect:card_model::Effect::CopySpell{
                            haste_and_sacrifice:None,what:card_model::ObjRef::This, count:card_model::Amount::X, copier:None,new_targets:false,uncopyable:false,except
                        }}) if targets.is_empty() && groups.is_empty() && except.is_empty());
                    if granted || !from_creatures || !copies || !matches!(a,AbilityDef::Triggered{
                        when:Trigger::CastThisSacrificed,intervening_if:None,once_each_turn:false,..
                    }) {
                        p.push(self.slot.at("a sacrifice cast trigger copies its own spell for each creature paid".into()));
                    }
                }
                if when.events().iter().any(|e| matches!(e, Trigger::EntersKicker(_) | Trigger::CastThisKicker(_)))
                    && (granted || !matches!(when, Trigger::EntersKicker(_) | Trigger::CastThisKicker(_))
                        || !c.abilities.iter().any(|a| matches!(a, AbilityDef::KickerPair(_))))
                {
                    p.push(self.slot.at("a numbered kicker trigger must be linked to its own printed pair".into()));
                }
                // CR 107.3a,m: the spell's own cast trigger and
                // the permanent's own enters trigger inherit its X.
                let cast_x = card_has_x
                    && !granted
                    && matches!(when, Trigger::CastThis | Trigger::CastThisSacrificed | Trigger::CastThisKicked(_));
                let entry_x = (card_has_x || kicker_x)
                    && !granted
                    && !instant_or_sorcery
                    && matches!(
                        when,
                        Trigger::Enters(
                            card_model::ObjFilter::This | card_model::ObjFilter::ThisMatching(_)
                        ) | Trigger::EntersKicked(_)
                    );
                // CR 107.3e,k, 702.29c. Require this card's
                // own variable activation for a self-cycle trigger.
                let cycle_x= !granted && matches!(when,Trigger::Cycles{this:true,..}) &&
                    c.abilities.iter().any(|a|matches!(a,AbilityDef::Activated{cycling:true,cost,..} if cost.mana.as_ref().is_some_and(|m|m.has_x())));
                // CR 701.37c. Require the source's own
                // monstrosity X instruction for a reference to X.
                let monstrous_x = !granted && *when == Trigger::BecomesMonstrous
                    && c.abilities.iter().any(|a| matches!(a,
                        AbilityDef::Activated { from: ActivationZone::Battlefield,
                            body: Body::Effect(mode), .. }
                            if matches!(mode.effect, Effect::Monstrosity(Amount::X))
                              || matches!(&mode.effect,Effect::Seq(steps)
                                  if matches!(steps.as_slice(), [Effect::SetX(_),Effect::Monstrosity(Amount::X)]))
                    ));
                let source = if *when == Trigger::CastRememberedCard {
                    BodySource::GraveyardCast
                } else if entry_x {
                    BodySource::Entry
                } else {
                    BodySource::Trigger
                };
                // D-1502. Retain X only from a direct one-shot
                // instruction on this spell, paired by ability index.
                let delayed_x = granted && card_has_x && instant_or_sorcery
                    && matches!(when,Trigger::Cast{by:Who::You,nth:None,copies:false,..})
                    && matches!(body,Body::Effect(Mode{effect:Effect::CopySpell{what:ObjRef::Triggering,count:Amount::X,..},..}))
                    && matches!(c.spell_ability(),Some(Body::Effect(Mode{effect:Effect::DelayedTrigger{
                        ability,window:card_model::DelayWindow::ThisTurn,amount:Some(Amount::X),objects:None,player:None,every_time:false,..
                    },..})) if usize::from(*ability)==i);
                check_body(body, entry_x || cast_x || cycle_x || monstrous_x || delayed_x, source, &mut |m| {
                    p.push(self.slot.at(m))
                });
            }
            AbilityDef::Static {
                affected,
                effects,
                only_if,
            } => {
                authored_parts(effects, Some(affected), &mut |m| p.push(self.slot.at(m)));
                if effects.iter().any(|effect| matches!(effect,
                    cm::ContinuousEffect::SetCraftPower | cm::ContinuousEffect::GainCraftKeywords(_)))
                    && (granted || only_if.is_some() || back != Some(Layout::Transform)
                        || !matches!(effects.as_slice(),
                            [cm::ContinuousEffect::SetCraftPower] if c.has_type(CardType::Creature)
                                && c.power == Some(0) && c.toughness == Some(0))
                            && !matches!(effects.as_slice(),
                                [cm::ContinuousEffect::GainCraftKeywords(listed)] if !listed.is_empty()))
                {
                    p.push(self.slot.at("craft characteristics require a printed static ability on the transformed face".into()));
                }
                if effects.is_empty() {
                    p.push(self.slot.at("a static ability needs at least one effect".into()));
                }
                // D-091: off the battlefield an effect changes types, colors and keywords,
                // and grants graveyard abilities; nothing that needs a permanent (power and
                // toughness, control, losing abilities).
                if let card_model::Affected::InZones { zones, cards } = affected {
                    let elsewhere = zones
                        .iter()
                        .any(|z| *z != card_model::AffectZone::Battlefield);
                    for e in effects {
                        use card_model::ContinuousEffect as C;
                        let fits = match e {
                            C::AddTypes { .. }
                            | C::AddChosenType
                            | C::AddChosenColor
                            | C::AddAllCreatureTypes
                            | C::SetColors(_)
                            | C::AddKeywords(_) => true,
                            C::LoseCreatureTypes => effects.as_slice()==[C::LoseCreatureTypes,C::AddChosenType] && cards.types==[card_model::CardType::Creature],
                            C::GrantAbilities(idx) => {
                                idx.iter().all(|i| match c.granted.get(*i as usize) {
                                    Some(AbilityDef::AlternativeCost(cost)) if matches!(cost.kind,card_model::AltKind::Miracle{..}) =>
                                        a.fixed_miracle_grant().is_some_and(|(_,index)|index==*i),
                                    Some(AbilityDef::AlternativeCost(cost)) if matches!(cost.kind,card_model::AltKind::ReducedMiracle{..}) =>
                                        a.hand_miracle_grant().is_some_and(|(_,index)|index==*i),
                                    Some(AbilityDef::AlternativeCost(cost)) if matches!(cost.kind,card_model::AltKind::Evoke) =>
                                        a.hand_evoke_grant().is_some_and(|(_,index)|index==*i),
                                    Some(AbilityDef::AlternativeCost(cost)) if matches!(cost.kind,card_model::AltKind::WebSlinging|card_model::AltKind::Emerge(_)|card_model::AltKind::GrantedBlitz{..}) =>
                                        stack_price == Some(*i),
                                    Some(AbilityDef::AlternativeCost(_)) => true,
                                    Some(AbilityDef::Triggered{..})=>cascade.is_some_and(|(_,ids)|ids.contains(i)) || storm==Some(*i) || ripple==Some(*i) || demonstrate==Some(*i) || replicate==Some(*i) || (!granted && !instant_or_sorcery && a.casualty_grant(c)==Some(*i)),
                                    Some(AbilityDef::SelfCostReduction(_))=>affinity==Some(*i),
                                    Some(AbilityDef::Rebound{..})=>a.rebound_grant(c)==Some(*i),
                                    Some(AbilityDef::Activated{cycling:true,..})=>a.hand_cycling_grant(c).is_some_and(|(index,_,_)|index==*i),
                                    Some(granted) if granted.is_ninjutsu() => a.hand_creature_grant() == Some(*i),
                                    Some(AbilityDef::Activated {
                                        from: ActivationZone::Graveyard,
                                        ..
                                    }) => zones.as_slice() == [card_model::AffectZone::Graveyard],
                                    _ => false,
                                })
                            }
                            _ => false,
                        };
                        if elsewhere && !fits {
                            p.push(self.slot.at(format!("{e:?} on objects off the battlefield")));
                        }
                    }
                }
                // The amount is counted inside the layer walk. A count that needs final
                // power or toughness would depend on other layer 7 effects (CR 613.4c).
                for e in effects {
                    // CR 604.3: a characteristic-defining ability defines its own card.
                    if let card_model::ContinuousEffect::SetPTBy { power, toughness } = e {
                        if *affected != card_model::Affected::This || only_if.is_some() {
                            p.push(self.slot.at(
                                "a characteristic-defining ability is about its own card, \
                                 unconditionally"
                                    .into(),
                            ));
                        }
                        if power.is_none() && toughness.is_none() {
                            p.push(self.slot.at(
                                "a characteristic-defining ability that defines nothing".into()
                            ));
                        }
                        if [power, toughness]
                            .into_iter()
                            .flatten()
                            .any(|a| !a.countable_in_layers())
                        {
                            p.push(self.slot.at(
                                "a characteristic-defining ability can't count that (CR 613.4a)"
                                    .into(),
                            ));
                        }
                        if c.power.is_none() || c.toughness.is_none() {
                            p.push(self.slot.at(
                                "defines the power or toughness of a card without them".into()
                            ));
                        }
                    }
                    // CR 604.3a, 613.4b. A static ability granted to an
                    // existing permanent can count other permanents to
                    // set its own base stats. Keep P/T dependencies out
                    // of that count, just like a printed CDA.
                    if let card_model::ContinuousEffect::SetBasePT { power, toughness } = e
                        && [power, toughness].into_iter().flatten().any(|a| match **a {
                            Amount::Fixed(_) => false,
                            Amount::Count(_) => {
                                !granted
                                    || *affected != card_model::Affected::This
                                    || only_if.is_some()
                                    || !a.countable_in_layers()
                            }
                            _ => true,
                        })
                    {
                        p.push(self.slot.at(
                            "a static ability can't set base power or toughness by an amount"
                                .into(),
                        ));
                    }
                    if matches!(e,card_model::ContinuousEffect::AuraProtection(_)
                         |card_model::ContinuousEffect::ProtectionKeepingAttachments
                         |card_model::ContinuousEffect::ProtectionKeepingAuras
                         |card_model::ContinuousEffect::ProtectionFromControlledColors) {
                        use card_model::{ContinuousEffect as Ce, Quality};
                        let linked = matches!(e,Ce::AuraProtection(Quality::ChosenColor)|Ce::ProtectionKeepingAttachments);
                        if matches!(e,Ce::ProtectionKeepingAttachments) && only_if.is_some(){
                            p.push(self.slot.at("preserving attached objects needs an unconditional grant".into()));
                        }
                        let supported = !matches!(e,Ce::AuraProtection(q)
                            if !matches!(q,Quality::Color(_) | Quality::ChosenColor | Quality::CardType(CardType::Enchantment)));
                        if granted || *affected!=card_model::Affected::Enchanted || !c.creature_types.iter().any(|t|t=="Aura")
                            || !supported
                            || (linked && c.abilities.iter().filter(|a| matches!(a,AbilityDef::Replacement{ replaces:card_model::Replaces::ThisEnters,with:card_model::ReplaceWith::Choose(card_model::ChoiceOf::Color) })).count()!=1)
                        {
                            p.push(self.slot.at("an attachment exception needs protection granted by the enchanting Aura".into()));
                        }
                    }
                    if matches!(e,card_model::ContinuousEffect::TriplePT{..}) {
                        p.push(self.slot.at("tripling needs a resolving instruction".into()));
                    }
                    if matches!(e,card_model::ContinuousEffect::ModifyByControllerCounters{..}) {
                        p.push(self.slot.at("a controller's counter count must be fixed as the modifier begins".into()));
                    }
                    if let card_model::ContinuousEffect::ModifyPTBy { power, toughness } = e {
                        for a in [&power.amount, &toughness.amount] {
                            if !a.countable_in_7c() {
                                p.push(self.slot.at(
                                    "a static ModifyPTBy can't count that in layer 7c (CR 613.4c)"
                                        .into(),
                                ));
                            }
                        }
                    }
                }
                // The affected set is worked out inside the layer walk, before power and
                // toughness are final (CR 613.4): it can't depend on them.
                if let card_model::Affected::Qualified { host, filter, .. } = affected {
                    selector(filter, &mut |m| p.push(self.slot.at(m)));
                    if *host
                        && !c
                            .creature_types
                            .iter()
                            .any(|t| t == "Aura" || t == "Equipment")
                    {
                        p.push(self.slot.at("only an Aura or Equipment has a host".into()));
                    }
                }
                if let card_model::Affected::All(s)
                | card_model::Affected::Qualified { filter: s, .. } = affected
                    && s.looks_at_pt()
                {
                    p.push(self.slot.at(
                        "a static ability can't select by power or toughness (CR 613)".into(),
                    ));
                }
            }
            AbilityDef::ConditionalReduction {
                only_if, spells, ..
            } if matches!(**only_if, card_model::Condition::CastFor(_))
                && !(**only_if
                    == card_model::Condition::CastFor(card_model::AltKindName::Dash)
                    && spells.as_ref() == Some(&card_model::Selector::default()))
                || (spells.is_none()
                    && matches!(**only_if, card_model::Condition::SourceMatches { .. })) =>
            {
                p.push(self.slot.at(
                    "a cost reduction can't test the cast mode or this spell as a permanent".into(),
                ));
            }
            AbilityDef::Offering(_) => {
                if granted || c.layout != Layout::Normal || !c.has_type(CardType::Creature) || c.has_type(CardType::Land)
                    || !c.mana_cost.as_ref().is_some_and(|m| !m.has_x() && !m.has_hybrid() && !m.has_phyrexian())
                    || c.abilities.iter().filter(|a| matches!(a, AbilityDef::Offering(_))).count()!=1
                    || c.abilities.iter().any(|a| !matches!(a, AbilityDef::Offering(_) | AbilityDef::Triggered{..} | AbilityDef::Static{..}
                        | AbilityDef::Activated{..} | AbilityDef::Mana{..} | AbilityDef::Replacement{..}))
                {
                    p.push(self.slot.at("offering needs one fixed-price creature spell with no competing cast choices".into()));
                }
            }
            AbilityDef::SacrificeNonlandDiscount => {
                if granted || !c.has_type(CardType::Creature) || c.has_type(CardType::Land)
                    || !c.mana_cost.as_ref().is_some_and(|m|!m.has_x())
                    || c.abilities.iter().filter(|a|matches!(a,AbilityDef::SacrificeNonlandDiscount)).count()!=1
                    || c.abilities.iter().any(|a|!matches!(a,AbilityDef::SacrificeNonlandDiscount|AbilityDef::Triggered{..}))
                    || !c.keywords.is_empty() || c.layout!=Layout::Normal {
                    p.push(self.slot.at("a nonland sacrifice discount needs a creature with one additional price and a fixed mana cost".into()));
                }
            }
            AbilityDef::ExileDiscount { each, .. } => {
                if granted || !instant_or_sorcery || *each == 0
                    || !c.mana_cost.as_ref().is_some_and(|m| m.has_x())
                    || c.abilities.len() != 2
                    || !matches!(c.spell_ability(), Some(Body::Effect(_)))
                    || !c.keywords.is_empty() || c.layout != Layout::Normal
                {
                    p.push(self.slot.at("an exile discount requires an independent X spell with a positive reduction".into()));
                }
            }
            AbilityDef::LifeForColor(_) => {
                if instant_or_sorcery || carried {
                p.push(self.slot.at("a life-for-color offer needs a battlefield source".into()));
                }
            }
            AbilityDef::FirstSpellCounterReduction { spells, .. } => {
                if instant_or_sorcery || granted || !cast_history_filter(spells, Who::Any) {
                    p.push(self.slot.at("the first spell discount needs a permanent and a cast-time filter".into()));
                }
            }
            AbilityDef::FirstInstantSorceryReduction { for_each, .. } => {
                let lands = card_model::Selector {
                    types: vec![CardType::Land],
                    controller: Who::You,
                    counters: for_each.counters.clone(),
                    ..Default::default()
                };
                if instant_or_sorcery
                    || !matches!(for_each.counters.as_slice(),
                        [card_model::CounterTest { min: 1, max: None, .. }])
                    || **for_each != lands
                {
                    p.push(self.slot.at("first colored reduction needs a battlefield source and a count of your marked lands".into()));
                }
            }
            AbilityDef::FlexibleSpellReduction(colors) => {
                if instant_or_sorcery || granted || colors.is_empty() ||
                    colors.iter().enumerate().any(|(i,c)| colors[..i].contains(c))
                {
                    p.push(self.slot.at("a flexible spell reduction needs distinct colors on a permanent's static ability".into()));
                }
            }
            AbilityDef::ColoredReduction { spells, colors } => {
                let kind = *spells
                    == card_model::Selector {
                        chosen: Some(card_model::OfChosen::Type),
                        ..Default::default()
                    }
                    || *spells
                        == card_model::Selector {
                            supertypes: vec![card_model::Supertype::Legendary],
                            ..Default::default()
                        }
                    || (matches!(spells.subtypes.as_slice(),[s] if card_model::is_creature_type(s))
                        && *spells
                            == card_model::Selector {
                                subtypes: spells.subtypes.clone(),
                                ..Default::default()
                            });
                if !kind
                    || instant_or_sorcery
                    || colors.is_empty()
                    || colors
                        .iter()
                        .enumerate()
                        .any(|(i, c)| colors[..i].contains(c))
                {
                    p.push(self.slot.at(
                        "colored reduction requires distinct colors for a spell type".into(),
                    ));
                }
            }
            AbilityDef::UntappedSpellMinimum(n) => {
                if granted || instant_or_sorcery || *n == 0 {
                    p.push(self.slot.at("a minimum spell cost requires a positive amount on a permanent's own static ability".into()));
                }
            }
            AbilityDef::PriorSpellTax => {
                if granted || instant_or_sorcery {
                    p.push(self.slot.at("a prior-spell tax requires a permanent's own static ability".into()));
                }
            }
            AbilityDef::SpellTax { amount, spells, .. } => {
                if (instant_or_sorcery && !carried)
                    || *amount == 0
                    || matches!(spells,cm::TaxSpells::WithoutType(kind) if !CardType::SPELL_TYPES.contains(kind))
                    || matches!(spells,card_model::TaxSpells::Types(ts)if ts.is_empty()||ts.contains(&card_model::CardType::Land)||ts.iter().enumerate().any(|(i,t)|ts[..i].contains(t)))
                {
                    p.push(self.slot.at(
                        "spell tax needs a positive amount and distinct spell types".into(),
                    ));
                }
            }
            AbilityDef::CommandReduction { spells, amount } => {
                if granted
                    || instant_or_sorcery
                    || *amount == 0
                    || !spells.other
                    || !matches!(spells.subtypes.as_slice(),[s] if card_model::is_creature_type(s))
                {
                    p.push(self.slot.at(
                        "command zone reduction requires other spells of one creature type".into(),
                    ));
                }
            }
            AbilityDef::OriginReductionX(_) => {
                if !carried {
                    p.push(self.slot.at("a variable zone discount needs a resolving effect that fixes its amount".into()));
                }
            }
            AbilityDef::OriginReduction { amount, .. } | AbilityDef::PlotReduction(amount) | AbilityDef::UnlockReduction(amount) => {
                if *amount == 0 || (instant_or_sorcery && !granted) {
                    p.push(self.slot.at("a zone or special action discount needs a battlefield source and a positive amount".into()));
                }
            }
            AbilityDef::CountedReduction { count, .. } => {
                if a.resolved_life_discount().is_some() {
                    if !carried { p.push(self.slot.at("life gained for a spell discount must be fixed by a resolving effect".into())); }
                } else if matches!(**count, Amount::TotalPower(_)) {
                    if instant_or_sorcery || granted || **count != Amount::equipped_power()
                        || !c.card_types.contains(&CardType::Artifact)
                        || !c.creature_types.iter().any(|s| s == "Equipment") {
                        p.push(self.slot.at("a host power discount needs an Equipment and its equipped creature".into()));
                    }
                } else if instant_or_sorcery
                    || !matches!(**count, Amount::Count(_) | Amount::CountersOnThis(_) | Amount::SourcePower | Amount::OpponentDrawsThisTurn
                        | Amount::PlayerCounters { players: Who::You, highest: false, .. }
                        | Amount::LifeThisTurn { players: card_model::Who::Opponent, gained: false })
                {
                    p.push(self.slot.at(
                        "a counted spell reduction needs a supported count or history".into(),
                    ));
                }
            }
            AbilityDef::ActivationReduction {
                group:card_model::ActivationGroup::FirstTargetingYourCreature,
                amount,minimum_one,
            } => {
                if !matches!(amount,Some(1..)) || *minimum_one || instant_or_sorcery {
                    p.push(self.slot.at("a first creature target reduction needs a positive fixed amount on a permanent without a minimum".into()));
                }
            }
            AbilityDef::EnchantedAuraDiscount(amount)
            | AbilityDef::ActivationReduction {
                group: card_model::ActivationGroup::Equip {
                    which: card_model::EquipGroup::TargetingEnchanted,
                    ..
                },
                amount: Some(amount),
                ..
            } => {
                if *amount == 0 || !c.creature_types.iter().any(|s| s == "Aura") {
                    p.push(self.slot.at("a discount for the enchanted creature needs an Aura and positive amount".into()));
                }
            }
            AbilityDef::ActivationReduction {
                amount: Some(amount),
                ..
            }
            | AbilityDef::CostReduction { amount, .. }
            | AbilityDef::ConditionalReduction { amount, .. } => {
                if *amount == 0 {
                    p.push(self.slot.at("a cost reduction of nothing".into()));
                }
            }
            AbilityDef::ActivationReduction { amount: None, .. } => {}
            AbilityDef::SharedExiledTypeReduction => {
                if granted || instant_or_sorcery {
                    p.push(self.slot.at("shared exiled types require a printed permanent ability".into()));
                }
            }
            AbilityDef::ImprintReduction(n) => {
                if granted || instant_or_sorcery || *n == 0 {
                    p.push(self.slot.at("an imprint reduction needs a positive amount on its permanent".into()));
                }
            }
            AbilityDef::XMinimumOne => {
                if granted || !instant_or_sorcery || c.layout!=Layout::Normal || back.is_some()
                    || !c.mana_cost.as_ref().is_some_and(|m|m.has_x())
                    || c.abilities.iter().filter(|a|matches!(a,AbilityDef::XMinimumOne)).count()!=1
                    || c.abilities.iter().any(|a|matches!(a,AbilityDef::AlternativeCost(_)))
                {
                    p.push(self.slot.at("a positive printed X requires an ordinary spell with an X mana cost".into()));
                }
            }
            AbilityDef::XMaxPlayers => {
                if granted || !instant_or_sorcery || !c.mana_cost.as_ref().is_some_and(|m| m.has_x())
                    || !matches!(c.spell_ability(),Some(Body::Effect(Mode {effect:Effect::DigUntil{count:Amount::X,..},targets,..})) if targets.is_empty())
                    || c.abilities.iter().filter(|a|matches!(a,AbilityDef::XMaxPlayers)).count()!=1 {
                    p.push(self.slot.at("a player bound requires a spell with an announced X reveal count".into()));
                }
            }
            AbilityDef::Strive(price)|AbilityDef::ExtraTargetCost(price)=>{
                let valid=matches!(c.spell_ability(),Some(Body::Effect(m))
                    if m.variable_targets()==Some(card_model::VariableTargets::AnyNumber));
                if granted||!instant_or_sorcery||c.layout!=Layout::Normal||back.is_some()
                    || !valid||price.mana_value()==0||price.has_x()||price.has_hybrid()||price.has_phyrexian()
                    || c.abilities.iter().filter(|a|matches!(a,AbilityDef::Strive(_)|AbilityDef::ExtraTargetCost(_))).count()!=1
                    || c.kicked_spell().is_some()||c.gift().is_some(){
                    p.push(self.slot.at("an extra target cost requires one group of any number of targets and a fixed mana increase".into()));
                }
            }
            AbilityDef::TargetReduction { valid, amount } => {
                // D-231. Fixed slots give an independent choice for
                // each target (or a group of distinct targets). Mixing
                // several different rebates needs a joint search.
                let one = c
                    .abilities
                    .iter()
                    .filter(|a| matches!(a, AbilityDef::TargetReduction { .. }))
                    .count()
                    == 1;
                // Never turn "Creature" into a different zone's filter
                // on a spell that can also target a card in another zone.
                let compatible = |target: &TargetFilter| match valid.as_ref() {
                    TargetFilter::Permanent(_) => matches!(
                        target,
                        TargetFilter::Creature
                            | TargetFilter::Permanent(_)
                            | TargetFilter::AnyTarget
                            | TargetFilter::PlayerOr(_)
                            | TargetFilter::OpponentOr(_)
                    ),
                    TargetFilter::SpellMatching(_) => {
                        matches!(target, TargetFilter::Spell | TargetFilter::SpellMatching(_))
                    }
                    TargetFilter::Targeting { base, .. } => match target {
                        TargetFilter::Targeting { base: actual, .. } => actual == base,
                        _ => target == base.as_ref(),
                    },
                    TargetFilter::CardInGraveyard { .. } => {
                        matches!(target, TargetFilter::CardInGraveyard { .. })
                    }
                    _ => false,
                };
                let fixed = match c.spell_ability() {
                    Some(Body::Effect(m)) => {
                        !m.targets.is_empty()
                            && m.targets.iter().all(compatible)
                            && m.groups.iter().all(|g| {
                                g.variable.is_none()
                                    && g.division.is_none()
                                    && !g.one_graveyard
                                    && g.pair.is_none()
                                    && m.distinct_partner(usize::from(g.first)).is_none()
                            })
                    }
                    None => c.enchant().as_ref().is_some_and(compatible),
                    _ => false,
                };
                let filter = match valid.as_ref() {
                    TargetFilter::Permanent(v) => {
                        !v.is_empty() && v.iter().all(|s| s.simple_branch() && !s.other)
                    }
                    TargetFilter::SpellMatching(s) => {
                        s.simple_branch() && !s.other && s.controller == card_model::Who::Any
                    }
                    TargetFilter::Targeting { base, targets } => {
                        matches!(**base, TargetFilter::OnStack { abilities:true, single_target:false })
                            && !targets.is_empty()
                            && targets.iter().all(|t| matches!(t, card_model::CastTarget::Permanent(s)
                                if s.simple_branch() && !s.other))
                    }
                    TargetFilter::CardInGraveyard {
                        cards: s,
                        whose: card_model::Who::Any,
                    } => s.simple_branch() && !s.other && s.controller == card_model::Who::Any,
                    _ => false,
                };
                if granted
                    || !one
                    || !fixed
                    || !filter
                    || *amount == 0
                    || c.abilities.iter().any(|a| {
                        matches!(a,AbilityDef::AlternativeCost(alt)
                        if matches!(alt.kind,card_model::AltKind::Overload(_)|card_model::AltKind::Cleave(_)))
                    })
                {
                    p.push(self.slot.at(
                        "a target discount needs one fixed reduction on a targeted, nonmodal spell"
                            .into(),
                    ));
                }
            }
            AbilityDef::SelfCostReduction(a) => {
                if matches!(a, Amount::X | Amount::SourcePower) {
                    p.push(self.slot.at(
                        "a spell's own cost reduction can't depend on X or its power".into(),
                    ));
                }
            }
            AbilityDef::Enchant(TargetFilter::ReanimatedCreature | TargetFilter::Creature)
                if granted => {}
            AbilityDef::Enchant(f) => {
                if !(c.has_type(CardType::Enchantment)
                    && c.creature_types.iter().any(|t| t == "Aura"))
                {
                    p.push(self.slot.at("only Auras have enchant (CR 702.5a)".into()));
                }
                if !matches!(
                    f,
                    TargetFilter::Creature
                        | TargetFilter::Permanent(_)
                        | TargetFilter::Player
                        | TargetFilter::Opponent
                ) && *f != TargetFilter::graveyard_creature()
                {
                    p.push(self.slot.at("unsupported Aura enchant restriction".into()));
                }
            }
            AbilityDef::Replacement { replaces, with } => {
                if matches!(replaces,Replaces::Damage{delirium:true,..}) && (
                    carried || granted || instant_or_sorcery
                    || !matches!(replaces, Replaces::Damage { your_turn:None, combat:Some(false), ..})
                    || !matches!(with,ReplaceWith::Scale(card_model::Calc::Times(2)))
                ) {
                    p.push(self.slot.at("delirium requires a permanent doubling noncombat damage".into()));
                }
                if matches!(replaces,Replaces::RememberedInstantOrSorceryToGraveyard)
                    && (!carried || lasting.iter().filter(|&&id|id==i).count()!=1
                        || !c.abilities.iter().any(|a|matches!(a,AbilityDef::Triggered{body:Body::Effect(mode),..}
                            if mode.paid_graveyard_cast().map(usize::from)==Some(i)))) {
                    p.push(self.slot.at("a spell type replacement needs its own paid graveyard cast".into()));
                }
                if matches!((replaces,with),(Replaces::RememberedSpellToGraveyard,ReplaceWith::LinkedExile))
                    && (!carried || !resolution_links.contains(&i) || lasting.iter().filter(|&&id|id==i).count()!=1) {
                    p.push(self.slot.at("a resolving linked exile needs one trigger for the spell".into()));
                }
                if matches!(with, ReplaceWith::ExileUntilEndStep{..}) &&
                    (!carried || (!matches!(replaces, Replaces::RememberedSpellToGraveyard) &&
                      !matches!(replaces,Replaces::Dies(sel) if *sel == card_model::Selector { controller:Who::You, ..Default::default() }))) {
                    p.push(self.slot.at("a temporary exile replacement must watch a resolving spell or permanents you control".into()));
                }
                if matches!(with,ReplaceWith::PreventThen{effect:card_model::AfterPrevention::CounterOnThis(_),..})
                    && !(!granted && !carried && !instant_or_sorcery
                        && matches!(with,ReplaceWith::PreventThen{per_source:true,always:true,..})
                        && matches!(replaces,Replaces::Damage{to:card_model::DamageTo::Player(Who::You),..}))
                {
                    p.push(self.slot.at("a counter on the prevention source needs damage to its controller once per dealer".into()));
                }
                if matches!(with,ReplaceWith::PreventThen{effect:card_model::AfterPrevention::GiveControl,..})
                    && !(!granted && !carried && !instant_or_sorcery
                        && matches!(with,ReplaceWith::PreventThen{per_source:false,always:true,..})
                        && matches!(replaces,Replaces::Damage{
                            by:None,to:card_model::DamageTo::Permanent(card_model::ObjFilter::This),
                            combat:None,by_zone:None,unblocked:false,untapped:false,delirium:false, your_turn:None
                        }))
                {
                    p.push(self.slot.at("a transfer on prevention must always apply to this permanent".into()));
                }
                if matches!(with,ReplaceWith::PreventThen{effect:card_model::AfterPrevention::DrawHalfEach,..})
                    && !(granted && !carried && matches!(with,ReplaceWith::PreventThen{per_source:true,always:true,..})
                        && matches!(replaces,Replaces::Damage{
                            by:Some(card_model::ObjFilter::This),to:card_model::DamageTo::Player(Who::Any),
                            combat:Some(true),by_zone:None,unblocked:false,untapped:false,delirium:false, your_turn:None
                        }))
                {
                    p.push(self.slot.at("paired draws require a granted ability preventing its own combat damage to players".into()));
                }
                if let ReplaceWith::PreventThen{effect:card_model::AfterPrevention::RemoveAndRadiate{kind},always,per_source}=with
                    && (carried || granted || instant_or_sorcery || !always || *per_source
                        || !counter_shield(replaces, *kind)) {
                    p.push(self.slot.at("radiation after prevention requires a permanent protected by counters of the kind it removes".into()));
                }
                if matches!(with,ReplaceWith::PreventThen{effect:card_model::AfterPrevention::ReturnDamage,..})
                    && !(carried && instant_or_sorcery && matches!(with,ReplaceWith::PreventThen{per_source:true,always:false,..}))
                {
                    p.push(self.slot.at("return damage requires per-source prevention by a resolved spell".into()));
                }
                if let ReplaceWith::ChooseTokensInstead(choices)=with
                    && (carried || granted || instant_or_sorcery || !(2..=255).contains(&choices.len()) ||
                        choices.iter().enumerate().any(|(i,k)|k.trim().is_empty() || choices[..i].contains(k))) {
                        p.push(self.slot.at("a token choice requires distinct templates on a permanent".into()));
                }
                if matches!(with,ReplaceWith::ExileAndTakeExtraTurn) && (carried || granted || instant_or_sorcery) {
                    p.push(self.slot.at("exiling this permanent and adding a turn needs its own permanent replacement".into()));
                }
                if let ReplaceWith::ExileAndCreateToken(token)=with
                    && (carried || granted || instant_or_sorcery || token.trim().is_empty()) {
                    p.push(self.slot.at("exile and create a token needs a template and a permanent's own replacement".into()));
                }
                if matches!(with,ReplaceWith::ExileThenTrigger{..}) && (carried || granted || instant_or_sorcery) {
                    p.push(self.slot.at("reflexive exile requires a permanent's own replacement".into()));
                }
                if matches!(with,ReplaceWith::FirstTokensAsOtherCreature) && (carried || granted || instant_or_sorcery) {
                    p.push(self.slot.at("choosing a creature to copy needs a permanent's own replacement".into()));
                }
                if matches!(with,ReplaceWith::FirstTokensAsEnchanted) && (carried || granted ||
                    !c.creature_types.iter().any(|t|t=="Aura") ||
                    !matches!(c.enchant(), Some(TargetFilter::Creature|TargetFilter::Permanent(_)))) {
                    p.push(self.slot.at("copying an enchanted permanent needs an Aura enchanting a permanent".into()));
                }
                if matches!(with,ReplaceWith::FirstTokensAsEquipped) && (carried || granted || !c.creature_types.iter().any(|t|t=="Equipment")) {
                    p.push(self.slot.at("a token copy model requires an Equipment's own replacement".into()));
                }
                if matches!(with,ReplaceWith::EntersAsRememberedCopy) && (!carried ||
                    !matches!(replaces, Replaces::OtherEnters(sel) if *sel==card_model::Selector{types:vec![card_model::CardType::Creature,card_model::CardType::Planeswalker],..Default::default()})){
                    p.push(self.slot.at("copying the chosen creature needs a lasting creature or planeswalker entry replacement".into()));
                }
                if let ReplaceWith::EntersWithCountersFromSpellValue { subtract } = with
                    && (!carried
                        || lasting.iter().filter(|&&index| index == i).count() != 1
                        || !c.abilities.iter().any(|a| crate::validation::links::spell_value_entry(a, i, *subtract)))
                {
                    p.push(self.slot.at("a spell-value entry grant needs the qualifying creature cast and a lasting replacement".into()));
                }
                if matches!(with, ReplaceWith::EntersWithCountersFromSource(_)) && !carried {
                    p.push(self.slot.at("an entry counter count needs a lasting replacement".into()));
                }
                if matches!(with, ReplaceWith::EntersWithCountersForTypes(types) if !carried || types.is_empty()) {
                    p.push(self.slot.at("entry type count requires a lasting replacement and creature types".into()));
                }
                if matches!(with, ReplaceWith::DamagePlus(_)) && (granted || instant_or_sorcery) {
                    p.push(self.slot.at("a damage addition requires a permanent's own current value".into()));
                }
                // CR 111.2, 614.12. Only support template replacements
                // that can operate before a token has its own object ID.
                let template_entry=matches!(with,ReplaceWith::Devour {n:1..,..} |
                    ReplaceWith::EntersWithCounters{kind:card_model::CounterKind::TIME,n:1..});
                // CR 306.5b, 701.71a. Starting with zero loyalty
                // requires no modification to the creation event.
                let zero_loyalty=c.has_type(CardType::Planeswalker)&&c.loyalty==Some(0)
                    && matches!(with,ReplaceWith::EntersWithCounters{kind:card_model::CounterKind::LOYALTY,n:0});
                if c.token && *replaces == Replaces::ThisEnters && !zero_loyalty && !template_entry {
                    p.push(self.slot.at(
                        "a token's own \"enters\" replacement effect isn't supported".into(),
                    ));
                }
                let skip_part = carried && matches!((replaces, with),(Replaces::TurnPart(_), ReplaceWith::Skip));
                let ok = exile_uncast || skip_part || matches!(
                    (replaces, with),
                    (
                        Replaces::Untap | Replaces::Upkeep | Replaces::YourDrawStep | Replaces::ExtraTurn(_),
                        ReplaceWith::Skip
                    ) | (Replaces::EnchantedDestroyed, ReplaceWith::UmbraArmor)
                        | (
                            Replaces::Draw(card_model::DrawCondition::EmptyLibrary),
                            ReplaceWith::WinGame
                        )
                        | (
                            Replaces::Draw(
                                card_model::DrawCondition::Each | card_model::DrawCondition::Extra
                                    | card_model::DrawCondition::EmptyHand
                            ),
                            ReplaceWith::DrawForYou(2)
                        )
                        | (Replaces::Draw(card_model::DrawCondition::NextOfRemembered),
                           ReplaceWith::DrawInstead(card_model::DrawAction::ExileForPlay(_)))
                        | (Replaces::Draw(card_model::DrawCondition::Each),
                           ReplaceWith::DrawInstead(card_model::DrawAction::KeepOneOfThree | card_model::DrawAction::ChooseLandOrNonland | card_model::DrawAction::ExileHidden | card_model::DrawAction::ExileForTurn { .. }))
                        | (Replaces::Draw(card_model::DrawCondition::EmptyLibrary),
                           ReplaceWith::DrawInstead(card_model::DrawAction::ReturnCreatureOrLose))
                        | (
                            Replaces::Draw(card_model::DrawCondition::OpponentExtra),
                            ReplaceWith::DrawForYou(1)
                        )
                        | (Replaces::OpponentDrawsMultiple, ReplaceWith::DrawTogether)
                        | (Replaces::DrawWithSmallHand(_), ReplaceWith::DrawOneMore)
                        | (Replaces::OpponentMills,ReplaceWith::Scale(card_model::Calc::Plus(1..)|card_model::Calc::Times(2..)))
                        | (Replaces::ThisTurnsFaceUp|Replaces::ThisEnters,ReplaceWith::CopyUntilTurnedDown{..})
                        | (Replaces::ThisTurnsFaceUp, ReplaceWith::TurnUpCounters(_) | ReplaceWith::MayAttachOnTurnUp)
                        | (Replaces::RollDice, ReplaceWith::ExtraDie)
                        | (Replaces::FlipCoin, ReplaceWith::DoubleCoins)
                        | (Replaces::LoseMana, ReplaceWith::ConvertMana(_))
                        | (Replaces::Proliferate, ReplaceWith::Twice)
                        | (Replaces::CreateTokens, ReplaceWith::Twice|ReplaceWith::FirstTokensAsEquipped|ReplaceWith::FirstTokensAsEnchanted|ReplaceWith::FirstTokensAsOtherCreature|ReplaceWith::ChooseTokensInstead(_))
                        | (Replaces::LandProducesMultiple, ReplaceWith::OneColorless)
                        | (
                            Replaces::ProduceMana { .. },
                            ReplaceWith::Scale(card_model::Calc::Times(2 | 3))
                        )
                        | (
                            Replaces::Tokens { .. },
                            ReplaceWith::Scale(_)
                                | ReplaceWith::AddTokens { .. }
                                | ReplaceWith::ReplaceTokens(_)
                        )
                        | (Replaces::DamageLifeLoss { .. }, ReplaceWith::LifeFloor(1..))
                        | (Replaces::YourGameLoss, ReplaceWith::ExileAndSetLife(_))
                        | (Replaces::GainLife(_) | Replaces::GainLifeAtMost(_), ReplaceWith::LoseLifeInstead)
                        | (
                            Replaces::OpponentLosesLifeOnYourTurn,
                            ReplaceWith::Scale(card_model::Calc::Times(2))
                        )
                        | (
                            Replaces::Counters { .. }
                                | Replaces::Damage { .. }
                                | Replaces::GainLife(_)
                                | Replaces::GainLifeAtMost(_)
                                | Replaces::PlayerCounters { .. },
                            ReplaceWith::Scale(_)
                        )
                        | (
                            Replaces::Damage { .. },
                            ReplaceWith::Prevent
                                | ReplaceWith::PreventWithFullParty
                                | ReplaceWith::RaiseDamageToPower
                                | ReplaceWith::DamagePlus(_)
                                | ReplaceWith::PreventAmount(_)
                                | ReplaceWith::Redirect(_)
                                | ReplaceWith::PreventThen { .. }
                        )
                        | (
                            Replaces::Damage{to:card_model::DamageTo::Permanent(card_model::ObjFilter::This),..},
                            ReplaceWith::HealOtherDamage
                        )
                        | (
                            Replaces::Damage {
                                to: card_model::DamageTo::Permanent(_),
                                ..
                            },
                            ReplaceWith::DamageCounters(_)
                        )
                        | (
                            Replaces::Damage { to: card_model::DamageTo::Player(_), .. },
                            ReplaceWith::DamageMill
                        )
                        | (
                            Replaces::RememberedEnters { .. },
                            ReplaceWith::EntersWithCounters { .. }
                        ) | (
                            Replaces::RememberedEnters { per_command_cast:false },
                            ReplaceWith::EntersWithCountersAndKeyword { n: 1.., .. } | ReplaceWith::EntersWithCountersForTypes(_) | ReplaceWith::EntersWithCountersFromSource(_)
                            | ReplaceWith::EntersWithCountersFromSpellValue { subtract:1.. }
                        )
                        | (Replaces::PutCountersOnYourPermanents, ReplaceWith::Twice)
                        | (Replaces::EffectDiscard, ReplaceWith::OptionalLibraryTop)
                        | (
                            Replaces::UncontrolledOpponentCardToGraveyard,
                            ReplaceWith::LinkedExile
                        )
                        | (
                            Replaces::OpponentCardToGraveyard,
                            ReplaceWith::ExileWithCounter(card_model::CounterKind::VOID)
                        )
                        | (
                            Replaces::CardToGraveyard
                                | Replaces::ToGraveyard{..}
                                | Replaces::OpponentCardToGraveyard
                                | Replaces::ThisLeaves
                                | Replaces::RememberedLeaves
                                | Replaces::RememberedDies
                                | Replaces::RememberedDamagedDies {..}
                                | Replaces::RememberedSpellToGraveyard
                                | Replaces::RememberedInstantOrSorceryToGraveyard,
                            ReplaceWith::Exile
                        )
                        | (Replaces::RememberedSpellToGraveyard, ReplaceWith::LinkedExile)
                        | (Replaces::RememberedSpellToGraveyard, ReplaceWith::ExileUntilEndStep { .. })
                        | (Replaces::ThisDies,ReplaceWith::ExileAndTakeExtraTurn)
                        | (Replaces::Dies(_), ReplaceWith::ExileWithCounter(_) | ReplaceWith::LinkedExile | ReplaceWith::LinkedExileGainLife(1..) | ReplaceWith::ExileAndCreateToken(_) | ReplaceWith::ExileThenTrigger { .. } | ReplaceWith::ExileUntilEndStep { .. })
                        | (
                            Replaces::ThisDies | Replaces::Dies(_) | Replaces::ThisToGraveyard,
                            ReplaceWith::Exile
                                | ReplaceWith::ShuffleIntoLibrary
                                | ReplaceWith::RevealShuffleIntoLibrary
                        )
                        | (
                            Replaces::ThisEnters,
                            ReplaceWith::ReadAhead | ReplaceWith::Riot | ReplaceWith::Sunburst | ReplaceWith::Compleated | ReplaceWith::EntersPrepared | ReplaceWith::Daybound | ReplaceWith::StartDay | ReplaceWith::NoteLife | ReplaceWith::EntersEmblem{..} | ReplaceWith::EntersTapped
                                | ReplaceWith::EntersTappedWithCounters{n:1..,..}
                                | ReplaceWith::MayEnterTappedForCounters{
                                    kind:card_model::CounterKind::RAD | card_model::CounterKind::POISON
                                      | card_model::CounterKind::EXPERIENCE | card_model::CounterKind::ENERGY,
                                    n:1..}
                                | ReplaceWith::EntersWithCounters { .. }
                                | ReplaceWith::EntersWithCounted { .. }
                                | ReplaceWith::EntersWithDelvedSpells
                                | ReplaceWith::EntersWithReturnedManaValue
                                | ReplaceWith::EntersWithRolledCounters { sides:1..,.. }
                                | ReplaceWith::EntersWithIf { .. }
                                // Its own: "you" is whoever it enters under the control of.
                                | ReplaceWith::EntersTappedUnless(_)
                                | ReplaceWith::EntersTappedUnlessYou(_)
                                | ReplaceWith::EntersOnlyIfYou(_)
                                // "As this enters, choose …" (CR 614.12a).
                                | ReplaceWith::Choose(_)
                                | ReplaceWith::ChooseCreatureType(_)
                                | ReplaceWith::ChooseLandThenPayLife(1..)
                                | ReplaceWith::ChooseTypeWithCounters { .. }
                                | ReplaceWith::EntersByRemovingCounters { n: 1.., .. }
                                | ReplaceWith::Devour { n: 1.., .. }
                                | ReplaceWith::EntersAsCopy { .. }
                                | ReplaceWith::EntersAsCopyWithEmbalm { .. }
                                | ReplaceWith::ExileTwoToCopy
                                | ReplaceWith::EntersUnderOpponent
                                | ReplaceWith::ExchangeText
                        )
                        | (
                            Replaces::OtherEnters(_),
                            ReplaceWith::EntersAsRememberedCopy
                                | ReplaceWith::EntersUntapped
                                | ReplaceWith::EntersTapped
                                | ReplaceWith::EntersWithCounters { .. }
                                | ReplaceWith::EntersWithCounted { .. }
                                | ReplaceWith::EntersWithSourceMana { .. }
                                | ReplaceWith::EntersWithCountersByManaValue { then: 1.., otherwise: 1.., .. }
                                | ReplaceWith::EntersWithIf { test:card_model::EntryCondition::Check(_), n: 1.., .. }
                                | ReplaceWith::EntersAsCreature(_)
                                | ReplaceWith::EntersWithPowerAndSubtype(_)
                        )
                );
                if let ReplaceWith::ChooseCreatureType(list)=with && (list.is_empty() || list.iter().collect::<std::collections::BTreeSet<_>>().len()!=list.len()) {
                    p.push(self.slot.at("entry choice must list distinct creature types".into()));
                }
                if let ReplaceWith::EntersByRemovingCounters {types,..}=with
                    && (types.is_empty() || types.iter().enumerate().any(|(i,t)| !card_model::KeepByType::PERMANENT_TYPES.contains(t) || types[..i].contains(t))) {
                    p.push(self.slot.at("counter removal on entry needs distinct permanent types".into()));
                }
                if let ReplaceWith::EntersWithPowerAndSubtype(kind)=with
                    && (!card_model::is_creature_type(kind) || !matches!(replaces, Replaces::OtherEnters(s) if s.types==[card_model::CardType::Creature] && s.other)) {
                    p.push(self.slot.at("an additional creature type requires other entering creatures".into()));
                }
                if matches!(with, ReplaceWith::MayAttachOnTurnUp)
                    && (granted || !c.creature_types.iter().any(|t| t=="Aura")
                        || !c.abilities.contains(&AbilityDef::Enchant(TargetFilter::Creature))) {
                    p.push(self.slot.at("attachment as a permanent turns face up requires an Aura with enchant creature".into()));
                }
                if let ReplaceWith::CopyUntilTurnedDown{of,except}=with
                    && (granted || !creature || *of!=(card_model::Selector{types:vec![card_model::CardType::Creature],other:true,..Default::default()})
                        ||!matches!(except.as_slice(),[card_model::CopyExcept::HasAbilities(ids)] if matches!(ids.as_slice(),[id] if c.granted.get(usize::from(*id))==Some(&AbilityDef::upkeep_turn_down())))){
                    p.push(self.slot.at("copy until turned down needs another creature and the optional upkeep trigger".into()));
                }
                if let ReplaceWith::TurnUpCounters(amount)=with
                    && !matches!(amount,Amount::Fixed(1..))
                    && !matches!(amount,Amount::Count(sel) if sel.simple_branch()) {
                    p.push(self.slot.at("turn-up counters require a positive number or a battlefield count".into()));
                }
                // Counted without a resolving spell or ability to supply X or a trigger.
                // (Its own X — "enters with X counters" — is the X it was cast with.)
                let own_x = *replaces == Replaces::ThisEnters && card_has_x;
                if matches!(with,ReplaceWith::EntersWithReturnedManaValue)
                    && (granted || !creature || !c.abilities.iter().any(|a| matches!(a,
                        AbilityDef::AlternativeCost(card_model::AltCost{kind:card_model::AltKind::WebSlinging,..})))) {
                    p.push(self.slot.at("entry counters for a returned creature require web-slinging on this creature".into()));
                }
                if matches!(with,ReplaceWith::EntersWithDelvedSpells)
                    && (granted || !creature || !c.keywords.contains(&card_model::Keyword::Delve)){
                    p.push(self.slot.at("counting delved instant and sorcery cards requires a creature with delve".into()));
                }
                if matches!(with,ReplaceWith::EntersWithRolledCounters{..}) && (!own_x || granted) {
                    p.push(self.slot.at("entry dice require an X cost on the entering card".into()));
                }
                if let ReplaceWith::EntersWithCounted { amount, .. } = with
                    && !amount.stands_alone()
                    && !(own_x && amount.entry_x_multiplier().is_some())
                    && !(matches!(replaces,Replaces::OtherEnters(_))
                        && matches!(amount, Amount::SourcePower | Amount::SourceToughness))
                    && !(*replaces == Replaces::ThisEnters
                        && *amount == Amount::TimesKicked
                        && c.abilities.iter().any(|a| {
                            matches!(
                                a,
                                AbilityDef::OptionalCost {
                                    kind: card_model::OptionalCostKind::Multikicker(0),
                                    ..
                                }
                            )
                        }))
                {
                    p.push(self.slot.at(
                        "counters counted from something a replacement can't know".into(),
                    ));
                }
                if matches!(with, ReplaceWith::EntersOnlyIfYou(card_model::AsEnters::SacrificeLands{count:0,..})
                    | ReplaceWith::EntersTappedUnlessYou(card_model::AsEnters::SacrificeLands{..})) {
                    p.push(self.slot.at("sacrifice a positive number of lands to enter".into()));
                }
                if matches!(with, ReplaceWith::EntersOnlyIfYou(card_model::AsEnters::RevealOrControl(_))) {
                    p.push(self.slot.at("the subtype reveal affects tapped status only".into()));
                }
                if let ReplaceWith::ChooseTypeWithCounters { count, .. } = with
                    && count.chosen != Some(card_model::OfChosen::Type)
                {
                    p.push(self.slot.at(
                        "entry counter count must use the chosen creature type".into()
                    ));
                }
                if let ReplaceWith::EntersWithIf {
                    test: card_model::EntryCondition::Check(test),
                    ..
                } = with
                    && !matches!(test.as_ref(), Condition::Control { .. })
                    && !matches!(test.as_ref(), Condition::Compare {amount,..} if amount.stands_alone())
                {
                    p.push(self.slot.at(
                        "a condition unavailable before a permanent enters".into()
                    ));
                }
                // Judged before the permanent enters, with no spell or ability resolving.
                if let ReplaceWith::EntersTappedUnless(Condition::Compare { amount, .. }) = with
                    && !amount.stands_alone()
                {
                    p.push(self.slot.at(
                        "a condition counted from something a replacement can't know".into(),
                    ));
                }
                if !ok {
                    p.push(self.slot.at(format!(
                        "unsupported replacement {replaces:?} -> {with:?}"
                    )));
                }
            }
        }
    }
}
