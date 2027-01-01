//! Finish printed ordering, link related abilities and verify printed stars.

use super::super::{Tx, station_symbols};
use super::PrintedFace;
use card_model::{
    AbilityDef, ActivationZone, Body, CardDef, CardDest, Effect, Mode, ReplaceWith, Replaces,
    Trigger, TriggerStep, Who,
};

impl PrintedFace {
    pub(super) fn finish(self, tx: &mut Tx<'_>) -> CardDef {
        let face = tx.face;
        let Self {
            mut def,
            mut abilities,
            equips,
            station,
            next_class_level,
            starred,
            ..
        } = self;
        abilities.extend(equips.into_iter().map(|a| (usize::MAX, a)));
        let class = face.types.iter().any(|t| t == "Class");
        if (class && next_class_level != 4) || (!class && next_class_level != 2) {
            tx.block("kw:Class type or incomplete levels");
        }
        abilities.sort_by_key(|(i, _)| *i);
        def.abilities = abilities.into_iter().map(|(_, a)| a).collect();
        let defined = def.defined_pt();
        if (starred.0 && !defined.0) || (starred.1 && !defined.1) {
            tx.block("pt:variable");
        }
        // CR 607.2a. Only a Saga with a later chapter referring back
        // to these cards needs to remember the exiled objects.
        if def
            .abilities
            .iter()
            .any(crate::validation::links::linked_chapter_cast)
        {
            for a in &mut def.abilities {
                if let AbilityDef::Triggered {
                    when: Trigger::Chapter(1),
                    body: Body::Effect(mode),
                    ..
                } = a
                    && crate::validation::links::chapter_exile(mode, &mode.effect)
                {
                    mode.effect = Effect::Imprint(Box::new(mode.effect.clone()));
                }
            }
        }
        // CR 607.2a. Keep the first chapter's resolution-local choice
        // for its life gain and also link that exile to the later chapters.
        if def
            .abilities
            .iter()
            .any(crate::validation::links::value_chapter)
        {
            for a in &mut def.abilities {
                if let AbilityDef::Triggered {
                    when: Trigger::Chapter(1),
                    body:
                        Body::Effect(Mode {
                            effect: Effect::Seq(steps),
                            ..
                        }),
                    ..
                } = a
                    && let [effect, Effect::GainLife { .. }] = steps.as_mut_slice()
                    && let Effect::Note(exile) = effect
                    && crate::validation::links::permanent_from_own_graveyard(exile)
                {
                    *effect = Effect::Imprint(exile.clone());
                }
            }
        }
        // D-1797. Forge splits the two events of one printed linked
        // ability. Match only the choices its cost reduction reads.
        if def
            .abilities
            .contains(&AbilityDef::SharedExiledTypeReduction)
        {
            for a in &mut def.abilities {
                if let AbilityDef::Triggered {
                    when,
                    body: Body::Effect(m),
                    intervening_if: None,
                    once_each_turn: false,
                } = a
                    && crate::validation::links::shared_exile_event(when)
                    && crate::validation::links::linked_graveyard_choice(m, &m.effect)
                {
                    m.effect = Effect::Imprint(Box::new(m.effect.clone()));
                }
            }
        }
        // CR 114.4. Link only the exile instruction, never a subsequent
        // mana instruction or the costs of activating a loyalty ability.
        if def
            .abilities
            .iter()
            .any(crate::validation::links::entry_emblem)
        {
            for ability in &mut def.abilities {
                if let AbilityDef::Activated {
                    from: ActivationZone::Battlefield,
                    timing: card_model::Timing::Loyalty,
                    body: Body::Effect(mode),
                    ..
                } = ability
                {
                    let exile = match &mut mode.effect {
                        Effect::Seq(steps) => steps.first_mut(),
                        other => Some(other),
                    };
                    if let Some(exile) = exile
                        && matches!(
                            exile,
                            Effect::ExileTop { .. }
                                | Effect::Exile { .. }
                                | Effect::MoveAll {
                                    to: CardDest::Exile,
                                    ..
                                }
                        )
                    {
                        *exile = Effect::Imprint(Box::new(exile.clone()));
                    }
                }
            }
        }
        // D-978. The characteristic-defining ability reads the public
        // objects from the paired graveyard exile activation.
        if def
            .abilities
            .iter()
            .any(crate::validation::links::linked_card_stats)
        {
            let mut pairs = 0;
            for a in &mut def.abilities {
                if let AbilityDef::Activated {
                    body: Body::Effect(m),
                    from: ActivationZone::Battlefield,
                    ..
                } = a
                    && crate::validation::links::exiled_graveyard_group(m, &m.effect)
                {
                    m.effect = Effect::Imprint(Box::new(m.effect.clone()));
                    pairs += 1;
                }
            }
            if pairs != 1 {
                tx.block("static:expected one linked graveyard exile activation");
            }
        }
        // CR 607.2a–b. Mark the exile only on a definition that
        // actually refers to those cards. The validator rejects ambiguity.
        if def
            .abilities
            .iter()
            .any(crate::validation::links::returns_linked_creatures)
        {
            let owners = def
                .abilities
                .iter()
                .any(crate::validation::links::return_linked_to_owners);
            for a in &mut def.abilities {
                if owners
                    && let AbilityDef::Activated {
                        body: Body::Effect(mode),
                        from: ActivationZone::Battlefield,
                        ..
                    } = a
                    && crate::validation::links::exile_controlled_creature(mode, &mode.effect)
                {
                    mode.effect = Effect::Imprint(Box::new(mode.effect.clone()));
                }
                if let AbilityDef::Replacement {
                    replaces: Replaces::Dies(_),
                    with,
                    ..
                } = a
                    && *with == ReplaceWith::Exile
                {
                    *with = ReplaceWith::LinkedExile;
                }
                if let AbilityDef::Activated {
                    body: Body::Effect(m),
                    from: ActivationZone::Battlefield,
                    ..
                }
                | AbilityDef::Triggered {
                    when: Trigger::Enters(card_model::ObjFilter::This),
                    body: Body::Effect(m),
                    intervening_if: None,
                    once_each_turn: false,
                } = a
                    && crate::validation::links::exiled_graveyard_target(m, &m.effect)
                {
                    m.effect = Effect::Imprint(Box::new(m.effect.clone()));
                }
                if let AbilityDef::Triggered {
                    when:
                        Trigger::BeginningOf {
                            step: TriggerStep::BeginCombat,
                            whose: Who::You,
                        },
                    body: Body::Effect(m),
                    intervening_if: None,
                    once_each_turn: false,
                } = a
                    && crate::validation::links::optional_graveyard_exile(m, &m.effect)
                {
                    m.effect = Effect::Imprint(Box::new(m.effect.clone()));
                }
                if let AbilityDef::Triggered {
                    when: Trigger::Dies(_),
                    body: Body::Effect(m),
                    intervening_if: None,
                    once_each_turn: false,
                } = a
                    && crate::validation::links::opponents_exile_creatures(m, &m.effect)
                {
                    m.effect = Effect::Imprint(Box::new(m.effect.clone()));
                }
            }
        }
        def.granted = std::mem::take(&mut tx.granted);
        if let Some(n) = station
            && (starred != (false, false) || !station_symbols(&mut def, n))
        {
            tx.block("kw:Station symbols");
        }

        def
    }
}
