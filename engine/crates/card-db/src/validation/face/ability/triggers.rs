//! Values supplied by a trigger and conditions checked outside resolution.

use super::{AbilityCheck, Slot};
use crate::validation::face::{CastingCosts, FaceFacts, Grants};
use crate::validation::links::{graveyard_return, paid_after_life_check, pays_x_after_damage};
use crate::validation::targets::selector;
use card_model as cm;
use card_model::{
    AbilityDef, ActivationZone, Amount, Body, CardType, Condition, Effect, Mode, ObjRef,
    TargetFilter, Trigger, Who,
};

impl AbilityCheck<'_> {
    pub(super) fn trigger_context(&self, kicked_return: bool, p: &mut Vec<String>) {
        let i = self.slot.index();
        let granted = matches!(self.slot, Slot::Granted(_));
        let a = self.definition;
        let rules = &self.rules;
        let FaceFacts { c, .. } = self.face.facts;
        let Grants { delayed_amount, .. } = &self.face.grants;
        if (rules.has(|item| matches!(item, Trigger::UntapsDuringYourUntap))
            || rules.has(|e| {
                matches!(
                    e,
                    cm::Effect::ExtraPhases {
                        after: cm::PhaseBoundary::CurrentBeginningStep,
                        ..
                    }
                )
            }))
            && (granted
                || !matches!(a,AbilityDef::Triggered {
                when: Trigger::UntapsDuringYourUntap, intervening_if: None, once_each_turn: false,
                body: Body::Effect(Mode {
                    targets, groups,
                    effect: Effect::ExtraPhases{
                        phase: cm::AddedPhase::Upkeep, after:cm::PhaseBoundary::CurrentBeginningStep,
                        count: Amount::Fixed(1),followed_by_main:false,untap_trigger:None
                    }
                })
            } if targets.is_empty() && groups.is_empty()))
        {
            p.push(self.slot.at(
                "an untap-step trigger needs one additional upkeep after the current step".into(),
            ));
        }
        if rules.has(|item| matches!(item, Trigger::RevealsFirstDraw(_)))
            && (granted
                || !matches!(
                    a,
                    AbilityDef::Triggered {
                        when: Trigger::RevealsFirstDraw(_),
                        ..
                    }
                )
                || !crate::validation::links::first_draw_reveal(c))
        {
            p.push(
                self.slot
                    .at("a first-draw reveal trigger needs its printed reveal instruction".into()),
            );
        }
        // CR 603.2. The phase wrapper is wired to the zone
        // change detectors. Other event families need their own
        // timing checks before accepting the same representation.
        if rules.has(|item| {
            matches!(item,Trigger::DuringPhase{event,..}
            if !matches!(event.as_ref(),Trigger::Enters(_)|Trigger::Dies(_)|Trigger::Leaves(_)))
        }) {
            p.push(
                self.slot
                    .at("phase restrictions need an entry, death or departure event".into()),
            );
        }
        // "That player" and "that much" need an event that has them.
        use card_model::CounterTrigger;
        for (word, needs_player, reads) in [
            ("TriggeringPlayer", true, rules.uses_triggering_player()),
            ("TriggeringAmount", false, rules.uses_triggering_amount()),
        ] {
            if !reads {
                continue;
            }
            let given = match a {
                AbilityDef::Triggered { when, .. } => when.events().iter().all(|t| match t {
                    // CR 603.12. Only the unique parent payment may
                    // supply a damage recipient to this reflexive ability.
                    Trigger::Reflexive => {
                        needs_player
                            && granted
                            && self
                                .face
                                .grants
                                .delayed
                                .iter()
                                .filter(|&&id| id == i)
                                .count()
                                == 1
                            && c.abilities.iter().any(|parent| {
                                pays_x_after_damage(parent, i) || paid_after_life_check(parent, i)
                            })
                    }
                    Trigger::PlayedLinkedCard => needs_player,
                    Trigger::OpponentDealsDamageToYou | Trigger::CastWithTargets(_) => true,
                    Trigger::SourceDamage { to, .. } => !needs_player || to.is_some(),
                    Trigger::Milled { group, .. } => {
                        !needs_player || *group != card_model::MillGroup::Batch
                    }
                    Trigger::YourUntapGroup
                    | Trigger::ManaAbilityResolves
                    | Trigger::EntersSquad
                    | Trigger::Scry
                    | Trigger::DamagedBySource
                    | Trigger::OpponentSourceDamage
                    | Trigger::DamagePreventedToYou
                    | Trigger::PlayersDamaged { .. } => !needs_player,
                    Trigger::CommitsCrime(_)
                    | Trigger::WhileSuspended(_)
                    | Trigger::ActivateAnyPermanent(_)
                    | Trigger::ActivatePermanent { .. }
                    | Trigger::OpponentDestroysNoncreature => needs_player,
                    Trigger::Damage {
                        per: card_model::DamagePer::Excess { together: true },
                        ..
                    } => false,
                    Trigger::Damage { to, .. } => {
                        !needs_player
                            || matches!(
                                to,
                                card_model::DamageTo::Player(_)
                                    | card_model::DamageTo::RememberedPlayer
                                    | card_model::DamageTo::PlayerWithMoreLands
                                    | card_model::DamageTo::EnchantedPlayer
                            )
                    }
                    Trigger::PlayerAttacksWhen { check, .. }
                        if matches!(
                            check.as_ref(),
                            card_model::AttackCheck::Against(_)
                                | card_model::AttackCheck::AgainstYouAtLeast(_)
                                | card_model::AttackCheck::AgainstYouAsMonarch
                        ) =>
                    {
                        needs_player
                            || matches!(
                                check.as_ref(),
                                card_model::AttackCheck::Against(card_model::Attacked::Player(
                                    Who::You
                                ))
                            )
                    }
                    Trigger::PlayerAttacks { .. } | Trigger::OpponentAttacked(_) => true,
                    // D-443. Preserve the controller at entry for both
                    // checks, before any later change of control.
                    Trigger::Enters(f) if f.enchanted_player_controls() => true,
                    Trigger::Enters(_) => {
                        needs_player
                            && matches!(
                                a,
                                AbilityDef::Triggered {
                                    intervening_if: Some(
                                        card_model::Condition::TriggeringPlayerControlsMore(_)
                                    ),
                                    ..
                                }
                            )
                    }
                    Trigger::RolledDie { .. }
                    | Trigger::Discovers(_)
                    | Trigger::RolledDice { .. }
                    | Trigger::RolledDiceResult { .. }
                    | Trigger::GainsLife(_)
                    | Trigger::ActiveOpponentGainsLife(_)
                    | Trigger::LosesLife(_)
                    | Trigger::PaysLife(_)
                    | Trigger::DiscardsMatching {
                        one_or_more: true, ..
                    }
                    | Trigger::PlayerCountersAdded { .. } => true,
                    Trigger::YouPutCounters { .. }
                    | Trigger::CountersPlaced {
                        how: CounterTrigger::OneOrMore | CounterTrigger::First,
                        ..
                    } => !needs_player,
                    // D-112: how many objects "one or more" matched.
                    Trigger::ChangesZone {
                        one_or_more: true, ..
                    } => !needs_player,
                    Trigger::ChangesZone {
                        from,
                        to,
                        one_or_more: false,
                        ..
                    } if from.is_empty() && to == &[card_model::AffectZone::Graveyard] => {
                        needs_player
                    }
                    // The controller of the spell or ability that targets it.
                    Trigger::Ward
                    | Trigger::BecomesTarget { .. }
                    | Trigger::FirstTargetThisTurn { .. }
                    | Trigger::OpponentTargets { .. }
                    | Trigger::OpponentTargetsCreatureOrSpell
                    | Trigger::PermanentTargeted { .. } => needs_player,
                    // Who cast it; the spells of its kind cast before it this turn.
                    Trigger::Cast {
                        copies: false,
                        nth: None,
                        ..
                    }
                    | Trigger::CastThis
                    | Trigger::CastThisSacrificed
                    | Trigger::CastThisReplicate
                    | Trigger::CastThisCasualty
                    | Trigger::CastThisKicked(_)
                    | Trigger::CastThisKicker(_) => true,
                    // Who drew or discarded, who cast the spell, whose step it is.
                    Trigger::FlippedCoin { .. }
                    | Trigger::Investigates { .. }
                    | Trigger::Proliferates(_)
                    | Trigger::SearchesOwnLibrary(_)
                    | Trigger::ActiveDraw(_)
                    | Trigger::ActiveOpponentDraws(_)
                    | Trigger::ChosenPlayerCasts
                    | Trigger::WatchedPlayerCasts
                    | Trigger::ActiveCast(_)
                    | Trigger::OutsideOwnTurnCast
                    | Trigger::EnchantedPlayerCasts { .. }
                    | Trigger::EnchantedPlayerDraws
                    | Trigger::FirstCastOfEach { .. }
                    | Trigger::CastSharingCreatureType
                    | Trigger::CastWhileAttacking
                    | Trigger::CastDuringCombat
                    | Trigger::CastAfterFirst { .. }
                    | Trigger::SpellCopied(_)
                    | Trigger::CastUnowned(_)
                    | Trigger::OpponentCastChosenNumber { .. }
                    | Trigger::Draws { .. }
                    | Trigger::DrawStepCard { .. }
                    | Trigger::PlaysLand { .. }
                    | Trigger::DiscardedByOpponent
                    | Trigger::Discards(_)
                    | Trigger::DiscardsMatching { .. }
                    | Trigger::Cast { .. }
                    | Trigger::CastTargeting { .. }
                    | Trigger::BeginningOf { .. }
                    | Trigger::EnchantedUpkeep
                    | Trigger::EnchantedFirstUpkeep
                    | Trigger::EnchantedPlayerStep { .. }
                    | Trigger::BecomesMonarch { .. }
                    | Trigger::DungeonCompleted
                    | Trigger::RingTempted
                    | Trigger::ChoosesRingBearer { .. }
                    | Trigger::FirstLife { .. }
                    | Trigger::Attacks(_)
                    | Trigger::AttacksAlone(_)
                    | Trigger::AttacksWhen { .. }
                    | Trigger::BecomesBlocked(_)
                    | Trigger::TappedForMana { .. }
                    | Trigger::UnblockedAttackOnYou
                    | Trigger::UnblockedAgainstPlayer(_)
                    | Trigger::Unblocked(_)
                    | Trigger::TokensCreated {
                        one_or_more: false, ..
                    } => needs_player,
                    _ => false,
                }),
                _ => false,
            } || (!needs_player
                && (kicked_return || (granted && delayed_amount.contains(&i))));
            if !given {
                p.push(self.slot.at(format!(
                    "{word}: the ability's trigger event doesn't have one"
                )));
            }
        }
        // D-123, D-128, D-153. Check the filters on cast, attack and counter events.
        if let AbilityDef::Triggered { when, .. } = a {
            let events = when.events();
            for (event_index, t) in events.iter().copied().enumerate() {
                if matches!(t, Trigger::OpponentsLostLifeForSpeed) {
                    p.push(
                        self.slot
                            .at("an inherent speed ability cannot be on a card".into()),
                    );
                }
                if matches!(
                    t,
                    Trigger::InitiativeUpkeep
                        | Trigger::InitiativeTaken
                        | Trigger::InitiativeCombatDamage
                        | Trigger::EnterRoom(_)
                ) {
                    p.push(
                        self.slot.at(
                            "initiative and room triggers are reserved for rules objects".into(),
                        ),
                    );
                }
                if matches!(t, Trigger::MonarchEndStep | Trigger::MonarchCombatDamage) {
                    p.push(
                        self.slot
                            .at("an inherent monarch ability cannot be on a card".into()),
                    );
                }
                if let Trigger::ActiveOpponentDraws(what) | Trigger::ActiveOpponentGainsLife(what) =
                    t
                {
                    selector(what, &mut |m| p.push(self.slot.at(m)));
                    if what.controller != card_model::Who::Any {
                        p.push(
                            self.slot
                                .at("an active opponent's permanent has a fixed controller".into()),
                        );
                    }
                }
                if let Trigger::Damage {
                    per: card_model::DamagePer::Excess { together },
                    ..
                } = t
                    && !matches!(t,Trigger::Damage{by:None,to:card_model::DamageTo::Permanent(card_model::ObjFilter::Matching(s)),combat:Some(false),..}
                        if (s.types==[CardType::Creature] || !*together && s.types==[CardType::Creature,CardType::Planeswalker])
                        && *s==(card_model::Selector{types:s.types.clone(),controller:Who::Opponent,..Default::default()}))
                {
                    p.push(self.slot.at("excess damage triggers require noncombat damage to opponents' creatures or planeswalkers".into()));
                }
                if matches!(
                    t,
                    Trigger::Damage {
                        per: card_model::DamagePer::SourceController,
                        ..
                    }
                ) && !matches!(t,Trigger::Damage{by:Some(card_model::ObjFilter::Matching(s)),to:card_model::DamageTo::Player(Who::You),combat:Some(true),..}
                    if *s==(card_model::Selector{types:vec![CardType::Creature],controller:Who::Opponent,..Default::default()}))
                {
                    p.push(self.slot.at("damage grouped by opponent requires combat damage from opposing creatures to you".into()));
                }
                if let Trigger::PlaysLand { by, land, from } = t {
                    selector(land, &mut |m| p.push(self.slot.at(m)));
                    // D-1233. The same land play must not supply two
                    // matching branches of a single triggered ability.
                    let overlap = |x, y| x == Who::Any || y == Who::Any || x == y;
                    if events[..event_index].iter().any(|other| {
                        matches!(other,
                            Trigger::PlaysLand { by: player, land: card, from: zone }
                            if (zone.is_none() || from.is_none() || from == zone)
                                && overlap(*by, *player) && overlap(land.owner, card.owner)
                        )
                    }) {
                        p.push(
                            self.slot.at(
                                "land play alternatives need disjoint origins, players or owners"
                                    .into(),
                            ),
                        );
                    }
                    if !land.land_play_filter()
                        || matches!(
                            from,
                            Some(
                                card_model::AffectZone::Battlefield | card_model::AffectZone::Stack
                            )
                        )
                    {
                        p.push(self.slot.at("unsupported land play restriction".into()));
                    }
                }
                if let Trigger::Dies(card_model::ObjFilter::ThisMatchingOr { this, other })
                | Trigger::Enters(card_model::ObjFilter::ThisMatchingOr { this, other }) = t
                {
                    selector(this, &mut |m| p.push(self.slot.at(m)));
                    selector(other, &mut |m| p.push(self.slot.at(m)));
                }
                if let Trigger::DiesWithCounters { what, test } = t {
                    match what {
                        card_model::ObjFilter::This => {}
                        card_model::ObjFilter::ThisOr(s) => {
                            selector(s, &mut |m| p.push(self.slot.at(m)))
                        }
                        _ => p.push(
                            self.slot
                                .at("counter condition needs a death of this permanent".into()),
                        ),
                    }
                    if !matches!((test.min, test.max), (0, Some(0)) | (1.., None)) {
                        p.push(self.slot.at("unsupported death counter comparison".into()));
                    }
                }
                if let Trigger::YouPutCounters { on: Some(what) } = t {
                    use card_model::ObjFilter;
                    match what {
                        ObjFilter::Matching(s) => selector(s, &mut |m| p.push(self.slot.at(m))),
                        ObjFilter::AnyOf(choices) if !choices.is_empty() => {
                            for s in choices {
                                selector(s, &mut |m| p.push(self.slot.at(m)));
                            }
                        }
                        _ => p.push(self.slot.at("unsupported counter recipient filter".into())),
                    }
                }
                if let Trigger::CountersPlaced {
                    what,
                    how,
                    by_you,
                    kind,
                } = t
                {
                    use card_model::ObjFilter;
                    if let ObjFilter::Matching(s) | ObjFilter::ThisOr(s) = what {
                        selector(s, &mut |m| p.push(self.slot.at(m)));
                    }
                    if (kind.is_none()
                        && !matches!(how, CounterTrigger::Each | CounterTrigger::First))
                        || matches!(how, CounterTrigger::Reaches(0))
                        || (*by_you
                            && matches!(how, CounterTrigger::First | CounterTrigger::Reaches(_)))
                        || (*how == CounterTrigger::Group
                            && !matches!(what, ObjFilter::Matching(_)))
                    {
                        p.push(
                            self.slot
                                .at("unsupported counter placement condition".into()),
                        );
                    }
                }
                if matches!(t, Trigger::ChosenOpponentLoses)
                    && !c
                        .abilities
                        .contains(&AbilityDef::AsTransformsChooseOpponent)
                {
                    p.push(
                        self.slot
                            .at("the chosen opponent needs an as-transform choice".into()),
                    );
                }
                if matches!(t, Trigger::ChosenCreatureLeaves)
                    && !c.abilities.iter().any(|entry| {
                        matches!(
                            entry,
                            AbilityDef::Triggered {
                                when: Trigger::Enters(card_model::ObjFilter::This),
                                body: Body::Effect(Mode {
                                    effect: Effect::ChooseCreatureAndModifyOthers { .. },
                                    ..
                                }),
                                ..
                            }
                        )
                    })
                {
                    p.push(
                        self.slot
                            .at("the chosen creature needs a linked entry choice".into()),
                    );
                }
                if let Trigger::PlayerAttacksWhen { check, .. } = t
                    && !matches!(
                        check.as_ref(),
                        card_model::AttackCheck::Against(_)
                            | card_model::AttackCheck::AgainstEnchantedPlayer
                            | card_model::AttackCheck::BetweenAuraPlayers
                            | card_model::AttackCheck::SourceOrYourCommander
                            | card_model::AttackCheck::AgainstYouAtLeast(1..)
                            | card_model::AttackCheck::AgainstYouAsMonarch
                            | card_model::AttackCheck::While(_)
                            | card_model::AttackCheck::FirstCombat { alone: false }
                            | card_model::AttackCheck::WithTotalPower { at_least: 1.. }
                            | card_model::AttackCheck::FirstWithTotalPower { at_least: 1.. }
                            | card_model::AttackCheck::WithOthers { at_least: 1.., .. }
                    )
                {
                    p.push(
                        self.slot
                            .at("unsupported condition on a player attack".into()),
                    );
                }
                if let Trigger::AttacksWhen { check, .. }
                | Trigger::PlayerAttacksWhen { check, .. } = t
                {
                    use card_model::AttackCheck;
                    match check.as_ref() {
                        AttackCheck::FirstWithTotalPower { .. }
                            if !matches!(t, Trigger::PlayerAttacksWhen { by: Who::You, .. })
                                || granted =>
                        {
                            p.push(self.slot.at("the first power threshold needs your own declaration and a printed watcher".into()));
                        }
                        AttackCheck::SourceOrYourCommander
                            if !matches!(t, Trigger::PlayerAttacksWhen { by: Who::You, .. }) =>
                        {
                            p.push(
                                self.slot
                                    .at("the source or a commander must be in your own attack"
                                        .into()),
                            );
                        }
                        AttackCheck::BetweenAuraPlayers
                            if !matches!(
                                t,
                                Trigger::PlayerAttacksWhen {
                                    by: Who::You | Who::Opponent,
                                    ..
                                }
                            ) || granted
                                || c.enchant() != Some(TargetFilter::Opponent) =>
                        {
                            p.push(self.slot.at(
                                "attacks between Aura participants need an opponent Aura".into(),
                            ));
                        }
                        AttackCheck::AgainstEnchantedPlayer
                            if !matches!(t, Trigger::PlayerAttacksWhen { by: Who::Any, .. })
                                || granted
                                || !matches!(
                                    c.enchant(),
                                    Some(TargetFilter::Player | TargetFilter::Opponent)
                                ) =>
                        {
                            p.push(self.slot.at(
                                "attacking the enchanted player needs a player Aura".into()
                            ));
                        }
                        AttackCheck::AgainstYouAsMonarch
                            if !matches!(
                                t,
                                Trigger::PlayerAttacksWhen {
                                    by: Who::Opponent,
                                    ..
                                }
                            ) =>
                        {
                            p.push(self.slot.at(
                                "an attack on the monarch requires an opponent declaration".into(),
                            ));
                        }
                        AttackCheck::AgainstYouAtLeast(_)
                            if matches!(t, Trigger::AttacksWhen { .. }) =>
                        {
                            p.push(self.slot.at(
                                "an attacker count against you needs a player declaration".into(),
                            ));
                        }
                        AttackCheck::WithOthers { what, .. } => {
                            if let Trigger::PlayerAttacksWhen { by, .. } = t
                                && *by != Who::You
                            {
                                p.push(
                                    self.slot
                                        .at("the source must attack with your creatures".into()),
                                );
                            }
                            selector(what, &mut |m| p.push(self.slot.at(m)))
                        }
                        AttackCheck::While(card_model::Condition::AttackingHighestLifePlayer)
                            if !matches!(
                                t,
                                Trigger::AttacksWhen {
                                    attacker: card_model::ObjFilter::This,
                                    ..
                                }
                            ) =>
                        {
                            p.push(self.slot.at(
                                "checking the defending player's life total requires this attacker"
                                    .into(),
                            ));
                        }
                        AttackCheck::While(card_model::Condition::Is { .. }) => {
                            p.push(
                                self.slot
                                    .at("a check on one object needs a resolution".into()),
                            );
                        }
                        AttackCheck::While(card_model::Condition::Compare { amount, .. })
                            if !amount.stands_alone() =>
                        {
                            p.push(
                                self.slot
                                    .at("attack condition requires a resolution".into()),
                            )
                        }
                        _ => {}
                    }
                }
                if let Trigger::FirstCastOfEach { subtype } = t
                    && !card_model::is_creature_type(subtype)
                {
                    p.push(
                        self.slot
                            .at("the separate first casts need a creature subtype".into()),
                    );
                }
                if let Trigger::Cast { spells, types, .. }
                | Trigger::CastTargeting { spells, types, .. } = t
                    && spells.iter().any(|s| s.resolving_mana_value().is_some())
                    && (!matches!(
                        t,
                        Trigger::Cast {
                            copies: false,
                            nth: None,
                            ..
                        }
                    ) || !types.is_empty()
                        || spells.len() != 1
                        || !spells[0].compares_cast_mana_value()
                        || granted)
                {
                    p.push(
                        self.slot
                            .at("unsupported mana value on a spell cast event".into()),
                    );
                }
                if let Trigger::CastTargeting { targets, .. } = t {
                    if targets.is_empty() {
                        p.push(self.slot.at("missing cast target filter".into()));
                    }
                    for target in targets {
                        if let card_model::CastTarget::Permanent(s) = target {
                            selector(s, &mut |m| p.push(self.slot.at(m)));
                        }
                    }
                }
            }
        }
        // D-112: the zone-change triggers the engine has (CR 603.10a, 603.6c, 400.2): one that
        // doesn't look back is judged in a public zone it went to (a graveyard, exile, the
        // battlefield) — never between hidden zones —, and entering from a graveyard (both an
        // entering and a leaving) isn't one of them.
        if let AbilityDef::Triggered { when, .. } = a {
            use card_model::AffectZone as Z;
            for t in when.events() {
                let Trigger::ChangesZone { from, to, .. } = t else {
                    continue;
                };
                let fits = if Trigger::looks_back(from, to) {
                    !to.contains(&Z::Battlefield)
                } else {
                    (!to.is_empty() && to.iter().all(|z| matches!(z, Z::Graveyard | Z::Exile)))
                        || (to == &[Z::Battlefield]
                            && !from.contains(&Z::Graveyard)
                            && !from.contains(&Z::Battlefield))
                        || (to == &[Z::Battlefield] && from == &[Z::Graveyard])
                };
                if !fits {
                    p.push(
                        self.slot
                            .at("a zone-change trigger the engine can't judge".into()),
                    );
                }
            }
        }
        // CR 508.3a. The counter is for the one attacking
        // permanent, never an arbitrary member of a group (D-2454).
        if rules.has(|e| {
            matches!(
                e,
                Effect::PutChosenCounter {
                    what: ObjRef::Triggering,
                    ..
                }
            )
        }) && !matches!(
            a,
            AbilityDef::Triggered {
                when: Trigger::Attacks(_) | Trigger::AttacksAlone(_) | Trigger::AttacksWhen { .. },
                ..
            }
        ) {
            p.push(self.slot.at(
                "a counter choice on the attacker requires an individual attack trigger".into(),
            ));
        }
        // D-112: "one or more" has no one object for "it" or "that card".
        if let AbilityDef::Triggered { when, .. } = a
            && when.events().iter().any(|t| {
                matches!(
                    t,
                    Trigger::ChangesZone {
                        one_or_more: true,
                        ..
                    } | Trigger::LeavesWithoutDying {
                        one_or_more: true,
                        ..
                    }
                )
            })
            && (rules.has(|obj| matches!(obj, ObjRef::Triggering | ObjRef::TriggeringCard))
                || rules.has(|by| matches!(by, cm::DamageBy::Triggering)))
        {
            p.push(
                self.slot
                    .at("\"it\" in an ability that triggers for one or more objects".into()),
            );
        }
    }

    pub(super) fn conditions(&self, p: &mut Vec<String>) {
        let granted = matches!(self.slot, Slot::Granted(_));
        let a = self.definition;
        let rules = &self.rules;
        let FaceFacts {
            c,

            instant_or_sorcery,
            ..
        } = self.face.facts;
        let CastingCosts { card_has_x, .. } = self.face.costs;
        // "If [something counted] is N or more" is asked with no spell or ability
        // resolving, and for a static ability inside the layer walk.
        let (cond, in_static) = match a {
            AbilityDef::Activated { only_if, .. } | AbilityDef::Mana { only_if, .. } => {
                (only_if.as_ref(), false)
            }
            AbilityDef::Triggered { intervening_if, .. } => (intervening_if.as_ref(), false),
            AbilityDef::Static { only_if, .. } => (only_if.as_ref(), true),
            AbilityDef::DoesntUntap { only_if, .. }
            | AbilityDef::UntapOtherPlayer { only_if, .. } => (only_if.as_deref(), false),
            AbilityDef::PlayerRule { only_if, .. } => (only_if.as_ref(), false),
            AbilityDef::CombatRule {
                rule:
                    card_model::CombatRule::Conditional { test, .. }
                    | card_model::CombatRule::CantBeBlockedIf { test, .. },
                ..
            } => (Some(test.as_ref()), false),
            AbilityDef::AlternativeCost(alt) => (alt.only_if.as_ref(), false),
            // CR 601.2f: asks the finished layer view, outside the walk.
            AbilityDef::ConditionalReduction { only_if, .. } => (Some(only_if.as_ref()), false),
            _ => (None, false),
        };
        // D-626. An unsolved Case checks its own end step twice.
        // The solved designation then enables its static abilities.
        let printed_case = !granted
            && c.has_type(CardType::Enchantment)
            && c.creature_types.iter().any(|t| t == "Case");
        if (matches!(
            cond,
            Some(
                card_model::Condition::ToSolve { .. }
                    | card_model::Condition::ToSolveWithoutSuspected(_)
            )
        ) || rules.has(|item| matches!(item, cm::Effect::SolveCase)))
            && !(printed_case
                && matches!(
                    a,
                    AbilityDef::Triggered {
                        when: Trigger::BeginningOf {
                            step: card_model::TriggerStep::EndStep,
                            whose: card_model::Who::You
                        },
                        intervening_if: Some(
                            card_model::Condition::ToSolve {
                                count: Amount::Count(_)
                                    | Amount::CastThisTurn { .. }
                                    | Amount::LifeThisTurn {
                                        players: card_model::Who::You,
                                        gained: true
                                    },
                                threshold: 1..
                            } | card_model::Condition::ToSolveWithoutSuspected(_)
                        ),
                        body: Body::Effect(Mode {
                            effect: Effect::SolveCase,
                            ..
                        }),
                        once_each_turn: false
                    }
                ))
        {
            p.push(
                self.slot.at(
                    "solving a Case requires its own end step with a supported condition".into(),
                ),
            );
        }
        if matches!(cond, Some(card_model::Condition::Solved))
            && !(printed_case
                && matches!(
                    a,
                    AbilityDef::Static {
                        affected: card_model::Affected::This,
                        ..
                    } | AbilityDef::PlayerRule {
                        who: card_model::Who::You,
                        ..
                    } | AbilityDef::Activated {
                        from: card_model::ActivationZone::Battlefield,
                        ..
                    }
                ))
        {
            p.push(self.slot.at("a solved permission requires a Case".into()));
        }
        // D-568. Preserve all the checks for the inner condition.
        let cond = if let Some(card_model::Condition::DuringTurn { other, .. }) = cond {
            // D-1498. A reduction can check the caster's earlier spells
            // using the same characteristics as the proposed spell.
            let first = matches!(a,AbilityDef::ConditionalReduction{spells:Some(filter),..}
                if matches!(other.as_ref(), card_model::Condition::Compare{
                    amount:Amount::CastThisTurn{by:Who::You,spells,from_your_hand:false,card_types:false},
                    cmp:card_model::Cmp::Exactly,n:0
                } if spells.as_slice()==core::slice::from_ref(filter)
                    && filter.types==[CardType::Creature]
                    && filter.keywords==[card_model::Keyword::Flying]
                    && filter.not_subtypes.len()==1));
            if (!first && !matches!(a, AbilityDef::Static { .. } | AbilityDef::PlayerRule { .. }))
                || matches!(**other, card_model::Condition::DuringTurn { .. })
            {
                p.push(
                    self.slot
                        .at("a combined turn condition needs an ordinary static ability".into()),
                );
            }
            Some(other.as_ref())
        } else {
            cond
        };
        if (rules.has(|item| matches!(item, cm::Condition::DeclaredAttackingYouOrWalker { .. }))
            || rules.has(|item| matches!(item, cm::Condition::NoneAttackedYou)))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::PlayerAttacks {
                        by: card_model::Who::Opponent,
                        with: None,
                        ..
                    },
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("a declaration condition needs an opponent's whole declaration".into()),
            );
        }
        if matches!(
            cond,
            Some(
                card_model::Condition::NoneAttackedYou
                    | card_model::Condition::DeclaredAttackingYouOrWalker { at_least: 0 }
            )
        ) {
            p.push(
                self.slot
                    .at("a declaration trigger needs a positive threshold".into()),
            );
        }
        if matches!(
            cond,
            Some(card_model::Condition::SourceCountersOrHand { .. })
        ) {
            p.push(
                self.slot
                    .at("counter or hand thresholds require a resolving instruction".into()),
            );
        }
        if matches!(cond, Some(Condition::PoisonedPlayerUnderAttack))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::PlayerAttacks {
                        by: Who::Any,
                        with: None,
                        at_least: 1
                    },
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("poisoned defenders require a complete attack declaration".into()),
            );
        }
        if matches!(cond, Some(Condition::NoOtherAttackerAtPlayer))
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::AttacksWhen { check, .. },
                ..
            } if matches!(check.as_ref(), card_model::AttackCheck::Against(card_model::Attacked::Player(_))))
        {
            p.push(
                self.slot
                    .at("checking the other attackers needs a direct attack on a player".into()),
            );
        }
        if matches!(cond, Some(Condition::AttackedOpponentHighestLife))
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::AttacksWhen { attacker: card_model::ObjFilter::This, check },
                ..
            } if matches!(check.as_ref(), card_model::AttackCheck::Against(card_model::Attacked::Player(Who::Any | Who::Opponent))))
        {
            p.push(
                self.slot
                    .at("the attacked player's life needs a direct attack on a player".into()),
            );
        }
        if matches!(cond, Some(card_model::Condition::AttackedOpponentMoreLife))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::OpponentAttacked(_),
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("a comparison about an attacked opponent requires that attack".into()),
            );
        }
        if matches!(cond, Some(card_model::Condition::ReturnedUnderYou)) {
            p.push(
                self.slot
                    .at("a returned card requires a resolving instruction".into()),
            );
        }
        if matches!(cond, Some(card_model::Condition::LibraryAtMost(_))) {
            p.push(
                self.slot
                    .at("a library comparison requires a resolving instruction".into()),
            );
        }
        if matches!(
            cond,
            Some(card_model::Condition::AttackingHighestLifePlayer)
        ) && !matches!(
            a,
            AbilityDef::Triggered {
                when: Trigger::AttacksWhen {
                    attacker: card_model::ObjFilter::This,
                    ..
                },
                ..
            }
        ) {
            p.push(
                self.slot
                    .at("a defending player's life total requires this creature's attack".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Condition::EquippedInCombatWith(..)))
            && !matches!(
                a,AbilityDef::Static{affected:card_model::Affected::Enchanted,only_if:Some(Condition::EquippedInCombatWith(kinds)),..}
                if !kinds.is_empty() && kinds.iter().all(|s|card_model::is_creature_type(s))
            )
        {
            p.push(self.slot.at(
                "checking the equipped creature's blockers requires a static ability on the host"
                    .into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Condition::DefenderControlsMore(..)))
            && !matches!(a,AbilityDef::Triggered {
                when:Trigger::Attacks(card_model::ObjFilter::This),
                intervening_if:Some(Condition::DefenderControlsMore(kind)),..
            } if !matches!(kind, CardType::Instant|CardType::Sorcery))
        {
            p.push(
                self.slot.at(
                    "a defender's permanent count needs an individual self-attack trigger".into(),
                ),
            );
        }
        if rules.has(|item| matches!(item, cm::Condition::DefendingThisAttack))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Attacks(_),
                    intervening_if: Some(Condition::DefendingThisAttack),
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("a defending player check requires an individual attacker".into()),
            );
        }
        if matches!(cond, Some(card_model::Condition::CastCreatureMana(0))) {
            p.push(
                self.slot
                    .at("spell payment must ask for at least one unit".into()),
            );
        }
        if matches!(
            cond,
            Some(
                card_model::Condition::Increment
                    | card_model::Condition::CastPaymentExceedsPower
                    | card_model::Condition::CastCreatureMana(_)
                    | card_model::Condition::CastWithManaFromThis
                    | card_model::Condition::CastTreasureMana
            )
        ) && !matches!(
            a,
            AbilityDef::Triggered {
                when: Trigger::Cast {
                    by: card_model::Who::You,
                    copies: false,
                    nth: None,
                    ..
                },
                ..
            }
        ) {
            p.push(
                self.slot
                    .at("payment comparison requires your own spell cast".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Effect::EvolveCounter))
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::Enters(card_model::ObjFilter::Matching(s)),
                intervening_if: Some(card_model::Condition::Evolve),
                body: Body::Effect(Mode {effect: Effect::EvolveCounter,targets,groups}),
                once_each_turn: false
            } if targets.is_empty() && groups.is_empty() && *s == (card_model::Selector {
                types: vec![CardType::Creature], other:true, controller:card_model::Who::You,
                ..card_model::Selector::default()
            }))
        {
            p.push(
                self.slot
                    .at("evolve placement requires the keyword trigger".into()),
            );
        }
        if matches!(cond, Some(card_model::Condition::SourceInCommand))
            && (granted
                || !matches!(
                    a,
                    AbilityDef::Triggered {
                        when: Trigger::BeginningOf {
                            step: card_model::TriggerStep::Upkeep,
                            whose: card_model::Who::You
                        },
                        ..
                    }
                ))
        {
            p.push(
                self.slot
                    .at("a command-only condition needs your upkeep trigger".into()),
            );
        }
        if matches!(cond, Some(card_model::Condition::Evolve))
            && !matches!(a, AbilityDef::Triggered {
                when: Trigger::Enters(card_model::ObjFilter::Matching(s)), ..
            } if s.types == [CardType::Creature] && s.controller == card_model::Who::You)
        {
            p.push(
                self.slot
                    .at("evolve requires a creature entering under your control".into()),
            );
        }
        if let Some(card_model::Condition::ControlGreatestManaValue(kind)) = cond
            && (matches!(
                kind,
                CardType::Instant | CardType::Sorcery | CardType::Kindred
            ) || !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::BeginningOf { .. },
                    ..
                }
            ))
        {
            p.push(self.slot.at(
                "a highest mana value comparison needs a permanent type and a step trigger".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::PlayerRef::YouAndAttackedPlayers))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::PlayersAttackedBy(_),
                    body: Body::Effect(Mode {targets,groups,effect:Effect::Seq(steps)}),
                    ..
                } if targets.is_empty() && groups.is_empty() && matches!(steps.as_slice(),[
                    Effect::Draw{who:card_model::PlayerRef::YouAndAttackedPlayers,amount:Amount::Fixed(1..)},
                    Effect::Discard{who:card_model::PlayerRef::YouAndAttackedPlayers,amount:Amount::Fixed(1..),
                        by:card_model::Picker::Random,shown:card_model::HandShown::No,cards,unless}
                ] if cards.is_empty() && unless.is_empty())
            )
        {
            p.push(self.slot.at(
                "an attacked player group requires a declaration naming those defenders".into(),
            ));
        }
        if matches!(cond, Some(card_model::Condition::TriggeringPlayerNotActive))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Draws {
                        who: card_model::Who::Opponent,
                        nth: None | Some(1)
                    } | Trigger::Cast {
                        by: card_model::Who::Opponent,
                        copies: false,
                        ..
                    },
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("a turn condition needs an opponent drawing or casting".into()),
            );
        }
        if let Some(card_model::Condition::ControlExceptEntering { what, at_least }) = cond
            && (*at_least == 0
                || !what.simple_branch()
                || what.other
                || what.controller != card_model::Who::You
                || !matches!(a, AbilityDef::Triggered {
                    when: Trigger::Enters(card_model::ObjFilter::Matching(s)), ..
                } if s == what))
        {
            p.push(
                self.slot
                    .at("other permanents require a matching single entrant".into()),
            );
        }
        if let Some(card_model::Condition::TriggeringPlayerControlsMore(of)) = cond
            && (!matches!(a, AbilityDef::Triggered { when, .. } if when.events().iter()
                .all(|t| matches!(t, card_model::Trigger::BeginningOf { .. } | card_model::Trigger::Enters(_))))
                || !of.simple_branch()
                || of.controller != card_model::Who::Any)
        {
            p.push(
                self.slot
                    .at("a permanent count comparison requires a step or entry trigger".into()),
            );
        }
        if matches!(cond, Some(card_model::Condition::TriggeringPlayerMost(_))) {
            p.push(
                self.slot
                    .at("the comparison with each other player is a resolving instruction".into()),
            );
        }
        // D-119: a condition about one object is judged only where an instruction is reached.
        if let Some(
            card_model::Condition::Is { .. }
            | card_model::Condition::TargetAtMost { .. }
            | card_model::Condition::TriggeringPlayerLifeAtMost(_)
            | card_model::Condition::CreatureDiedOtherThanTarget
            | card_model::Condition::ControlExceptTarget(_),
        ) = cond
        {
            p.push(
                self.slot
                    .at("a condition about one object only inside a resolving instruction".into()),
            );
        }
        if let Some(card_model::Condition::Compare { amount, .. }) = cond {
            // D-340. Payment is available at detection and stays with
            // the trigger even after that spell has left the stack.
            let cast_payment = matches!(
                amount,
                card_model::Amount::TriggeringSpellManaSpent
                    | card_model::Amount::TriggeringSpellManaShortfall
            ) && matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::Cast {
                        copies: false,
                        nth: None,
                        ..
                    },
                    ..
                }
            );
            // CR 107.3m. A permanent's own printed enters trigger
            // can check its spell's X before resolution.
            let entry_x = *amount == Amount::X
                && card_has_x
                && !granted
                && !instant_or_sorcery
                && matches!(
                    a,
                    AbilityDef::Triggered {
                        when: Trigger::Enters(card_model::ObjFilter::This),
                        ..
                    }
                );
            let recipient_life = matches!(amount, Amount::TriggeringPlayerLifeShortfall(1..))
                && matches!(a,AbilityDef::Triggered {
                    when:Trigger::Damage {
                        per:card_model::DamagePer::Recipient,
                        to:card_model::DamageTo::Player(Who::Opponent),
                        combat:Some(true),..
                    },
                    intervening_if:Some(card_model::Condition::Compare {cmp:card_model::Cmp::AtLeast,n:1,..}),
                    body: Body::Effect(mode),..
                } if mode.targets.is_empty() && matches!(&mode.effect,Effect::LoseLife {
                    who:card_model::PlayerRef::TriggeringPlayer,amount:loss
                } if loss==amount));
            let phase_hand = matches!(
                amount,
                Amount::HandOf(card_model::PlayerRef::TriggeringPlayer)
            ) && matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::BeginningOf {
                        whose: Who::Any | Who::Opponent,
                        ..
                    },
                    ..
                }
            );
            let received = *amount == Amount::SourceDamageReceivedThisTurn
                && !granted
                && matches!(
                    a,
                    AbilityDef::Triggered {
                        when: Trigger::Dies(card_model::ObjFilter::This),
                        ..
                    }
                );
            if !amount.stands_alone()
                && !cast_payment
                && !entry_x
                && !recipient_life
                && !phase_hand
                && !received
            {
                p.push(self.slot.at(
                    "a condition can't count something that needs the ability to resolve".into(),
                ));
            }
            if in_static && !amount.countable_in_layers() {
                p.push(
                    self.slot
                        .at("a static ability's condition can't count that (CR 613.4c)".into()),
                );
            }
        }
        if let AbilityDef::Triggered { when, .. } = a
            && when.events().iter().any(|t| t.own_graveyard_entry())
            && (granted || !when.own_graveyard_entry())
        {
            p.push(
                self.slot
                    .at("a card entering its own graveyard needs a single printed trigger".into()),
            );
        }
        if rules.has(|item| matches!(item, cm::Condition::PutLoreOnSourceThisTurn))
            && !(granted
                && matches!(
                    a,
                    AbilityDef::PlayerRule {
                        who: Who::You,
                        rule: cm::PlayerRule::PlayThose {
                            zone: cm::PlayZone::Exile,
                            or_exile: false,
                            any_type: false,
                            any_color: false,
                            colorless_as_color: false,
                            ..
                        },
                        only_if: Some(Condition::PutLoreOnSourceThisTurn),
                    }
                ))
        {
            p.push(self.slot.at(
                "lore placement on this source requires a permission for remembered exiled cards".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Condition::PlayedOutsideHandThisTurn))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::BeginningOf {
                        step: cm::TriggerStep::EndStep,
                        whose: Who::You,
                    },
                    intervening_if: Some(Condition::PlayedOutsideHandThisTurn),
                    ..
                }
            )
        {
            p.push(self.slot.at(
                "play outside your hand requires an intervening condition on your end step".into(),
            ));
        }
        if rules.has(|item| matches!(item, cm::Condition::SourceDamagedAnotherCreature))
            && (granted
                || !matches!(
                    a,
                    AbilityDef::Triggered {
                        when: Trigger::BeginningOf {
                            step: cm::TriggerStep::EndStep,
                            ..
                        },
                        intervening_if: Some(Condition::SourceDamagedAnotherCreature),
                        ..
                    }
                ))
        {
            p.push(
                self.slot.at(
                    "damage to another creature must be an end-step intervening condition".into(),
                ),
            );
        }
        if rules
            .has(|e| matches!(e, Effect::ReturnAuraOnEntrant) || e.returns_equipment_to_entrant())
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::EntersWhileInGraveyard(_),
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("a graveyard attachment needs the entering permanent".into()),
            );
        }
        if rules.has(|e| matches!(e, Effect::ReturnThisCardFaceDown))
            && !matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::TurnedFaceUpWhileInGraveyard,
                    ..
                }
            )
        {
            p.push(
                self.slot
                    .at("a face-down return of this card needs its own graveyard trigger".into()),
            );
        }
        // D-444, D-1713, D-2435. CR 113.6k,m. A printed graveyard
        // trigger can check its own presence before returning a target.
        if (matches!(cond, Some(Condition::SourceInYourGraveyard))
            || matches!(a, AbilityDef::Triggered { when, .. }
                if when.events().iter().any(|t| t.returns_from_graveyard())))
            && (granted || c.token || !graveyard_return(c, a))
        {
            p.push(
                self.slot
                    .at("unsupported graveyard trigger or card return".into()),
            );
        }
        // "This card" (off the battlefield) means something only where the ability works
        // from a hand, graveyard or the command zone, or triggers on cycling.
        if rules.has(|item| matches!(item, cm::ObjRef::ThisCard)) {
            let off_battlefield = match a {
                AbilityDef::Activated { from, .. } => *from != ActivationZone::Battlefield,
                AbilityDef::Triggered { when, .. } => when.events().iter().all(|t| {
                    matches!(t, Trigger::Cycles { this: true, .. })
                        || t.returns_from_graveyard()
                        || t.own_graveyard_entry()
                        || matches!(t, Trigger::EntersWhileInExile(_))
                }),
                _ => false,
            };
            if !off_battlefield {
                p.push(
                    self.slot
                        .at("\"this card\" in an ability that works on the battlefield".into()),
                );
            }
        }
    }
}
