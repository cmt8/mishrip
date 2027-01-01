//! Continuous changes, combat, control, and attachments.

use super::{CardType, Effect, EffectCheck, ObjRef, PlayerRef, TargetFilter, Who, selector};

pub(super) struct Lasting<'a> {
    pub(super) about: &'a Option<card_model::ObjRef>,
    pub(super) abilities: &'a [u16],
    pub(super) until_your_next_end_step: &'a bool,
    pub(super) until_your_turn_begins: &'a bool,
    pub(super) until_end_of_turn: &'a bool,
    pub(super) while_source: &'a bool,
    pub(super) until_your_next_turn: &'a bool,
}

impl EffectCheck<'_> {
    pub(super) fn change_door(
        &self,
        room: &Option<card_model::ObjRef>,
        allow_lock: &bool,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        let valid = match room {
            None => !allow_lock,
            Some(ObjRef::Target(i)) => matches!(mode.targets.get(*i as usize),
                    Some(TargetFilter::Permanent(v)) if matches!(v.as_slice(), [s]
                        if s.subtypes == ["Room"] && s.controller == card_model::Who::You)),
            _ => false,
        };
        if !valid {
            p("expected a Room you control for a door instruction".into());
        }
    }

    pub(super) fn backup(
        &self,
        count: &u32,
        grants: &[card_model::ContinuousEffect],
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        use card_model::ContinuousEffect as C;
        if *count == 0
            || mode.targets != [TargetFilter::Creature]
            || !mode.groups.is_empty()
            || grants.is_empty()
            || !grants.iter().all(|g| match g {
                C::AddKeywords(v) => !v.is_empty(),
                C::GrantAbilities(v) => !v.is_empty(),
                _ => false,
            })
        {
            p("backup needs counters, one creature and printed abilities".into());
        }
    }

    pub(super) fn exchange_or_sacrifice(&self, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        if matches!(e, Effect::SacrificeTargetOrDamage { amount: 0 }) {
            p("damage on declining a sacrifice must be positive".into());
        }
        if mode.effect != *e
            || !matches!(
                mode.targets.as_slice(),
                [TargetFilter::Creature | TargetFilter::Permanent(_)]
            )
            || !matches!(
                mode.groups.as_slice(),
                [card_model::TargetGroup {
                    first: 0,
                    count: 1,
                    min: 0,
                    variable: None,
                    pair: None,
                    division: None,
                    one_graveyard: false
                }]
            )
        {
            p(
                "this sacrifice instruction needs one optional permanent target as the whole mode"
                    .into(),
            );
        }
    }

    pub(super) fn destroy_matching(
        &self,
        what: &[card_model::Selector],
        attached_to_target: &Option<u8>,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        if what.is_empty() {
            p("DestroyMatching needs at least one filter".into());
        }
        for s in what {
            selector(s, p);
        }
        if let Some(i) = attached_to_target
            && !matches!(
                mode.targets.get(*i as usize),
                Some(TargetFilter::Creature | TargetFilter::Permanent(_))
            )
        {
            p("attachment host must be a permanent target".into());
        }
    }

    pub(super) fn require_block(
        &self,
        blocker: &card_model::ObjRef,
        attacker: &card_model::ObjRef,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        self.obj(blocker, p);
        self.obj(attacker, p);
        if !matches!(blocker,ObjRef::Target(i) if mode.targets.get(*i as usize)==Some(&TargetFilter::Creature))
            || *attacker != ObjRef::Triggering
        {
            p("a block requirement needs one target creature and the triggering attacker".into());
        }
    }

    pub(super) fn give_target_permanent(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        let optional_creature = mode.groups
            == [card_model::TargetGroup {
                first: 1,
                count: 1,
                min: 0,
                pair: None,
                one_graveyard: false,
                division: None,
                variable: None,
            }]
            && mode.targets
                == [
                    TargetFilter::Opponent,
                    TargetFilter::Permanent(vec![card_model::Selector {
                        types: vec![CardType::Creature],
                        controller: Who::You,
                        ..Default::default()
                    }]),
                ];
        if (!mode.groups.is_empty() && !optional_creature)
            || !matches!(
                mode.targets.as_slice(),
                [
                    TargetFilter::Player | TargetFilter::Opponent,
                    TargetFilter::Creature | TargetFilter::Permanent(_)
                ]
            )
        {
            p("giving a permanent away needs one player and one permanent target".into());
        }
    }

    pub(super) fn meld(
        &self,
        primary: &str,
        partner: &str,
        result: &str,
        kind: &card_model::CardType,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        if primary.trim().is_empty()
            || partner.trim().is_empty()
            || result.trim().is_empty()
            || primary == partner
            || primary == result
            || partner == result
            || !mode.targets.is_empty()
            || !matches!(
                kind,
                CardType::Creature | CardType::Artifact | CardType::Land
            )
        {
            p("invalid meld action".into());
        }
    }

    pub(super) fn exchange_artifact(&self, p: &mut dyn FnMut(String)) {
        let Self { mode, has_x, .. } = *self;
        if has_x
            || !mode.targets.is_empty()
            || !mode.groups.is_empty()
            || mode.effect != Effect::ExchangeArtifact
        {
            p(
                "a library artifact exchange must be a standalone effect with no announced X"
                    .into(),
            );
        }
    }

    pub(super) fn destroy_weaker(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if !mode.groups.is_empty()
            || mode.targets
                != [TargetFilter::Permanent(vec![card_model::Selector {
                    types: vec![card_model::CardType::Creature],
                    controller: card_model::Who::You,
                    ..Default::default()
                }])]
        {
            p("a lower power comparison requires your creature as the only target".into());
        }
    }

    pub(super) fn apply_controlled(
        &self,
        target: &u8,
        affected: &card_model::Selector,
        effects: &[card_model::ContinuousEffect],
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        if !matches!(
            mode.targets.get(*target as usize),
            Some(TargetFilter::Player | TargetFilter::Opponent)
        ) {
            p("changing a targeted player's permanents needs a player target".into());
        }
        selector(affected, p);
        if effects.is_empty() || affected.controller != card_model::Who::Any {
            p("expected a change to permanents of the targeted controller".into());
        }
    }

    pub(super) fn apply_within_target_power(
        &self,
        effects: &[card_model::ContinuousEffect],
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        use card_model::ContinuousEffect::*;
        if !matches!(mode.targets.as_slice(),[f] if f.requires_creature() || f.requires_land())
            || !mode.groups.is_empty()
            || effects.is_empty()
            || !effects
                .iter()
                .all(|e| matches!(e, ModifyPT(..) | AddKeywords(_)))
        {
            p("a power-limited grant needs a single land or creature target and temporary creature changes".into());
        }
    }

    pub(super) fn tap_targets_by_control(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if mode.targets.is_empty()
            || mode.targets.len() != mode.groups.len()
            || !mode
                .targets
                .iter()
                .all(|t| matches!(t, TargetFilter::Creature | TargetFilter::Permanent(_)))
            || !mode
                .groups
                .iter()
                .all(|g| g.count == 1 && g.min == 0 && g.variable.is_none())
            || !matches!(&mode.effect,Effect::Seq(v) if matches!(v.as_slice(),[
              Effect::TapTargetsByControl{untap_yours:true},
              Effect::TapTargetsByControl{untap_yours:false},
              Effect::GainLife{who:PlayerRef::You,..}
            ]))
        {
            p("untapping and tapping by control needs separate optional permanent targets".into());
        }
    }

    pub(super) fn turn_face_down(
        &self,
        what: &card_model::ObjRef,
        how: &card_model::FaceDown,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        if *how == card_model::FaceDown::Horror
            && *what == ObjRef::Target(0)
            && mode.variable_targets() == Some(card_model::VariableTargets::AnyNumber)
            && matches!(&mode.effect,Effect::EachTarget(inner) if inner.as_ref()==self.e)
            && mode.targets
                == [TargetFilter::Permanent(vec![card_model::Selector {
                    types: vec![CardType::Creature],
                    tapped: Some(true),
                    token: Some(false),
                    ..Default::default()
                }])]
        {
            return;
        }
        if !matches!(
            how,
            card_model::FaceDown::Turned | card_model::FaceDown::Cyberman
        ) || !(matches!(what, ObjRef::This)
            || *what == ObjRef::Target(0)
                && mode.targets == [TargetFilter::Creature]
                && mode.groups.is_empty())
        {
            p("turning face down needs a supported face and either the source or one target creature".into());
        }
        self.obj(what, p);
    }

    pub(super) fn tap_controlled(
        &self,
        i: &u8,
        what: &card_model::Selector,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        selector(what, p);
        if !matches!(
            mode.targets.get(*i as usize),
            Some(TargetFilter::Player | TargetFilter::Opponent)
        ) || what.controller != Who::Any
        {
            p("tapping a player's group needs a player target and an independent filter".into());
        }
    }

    pub(super) fn attach_any(
        &self,
        target: &u8,
        auras: &bool,
        equipment: &bool,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        if (!auras && !equipment)
            || !matches!(
                mode.targets.get(*target as usize),
                Some(
                    TargetFilter::Creature | TargetFilter::Permanent(_) | TargetFilter::PlayerOr(_)
                )
            )
        {
            p("attaching a group needs a host target and attachment kinds".into());
        }
    }

    pub(super) fn lasting(&self, args: Lasting<'_>, p: &mut dyn FnMut(String)) {
        let Lasting {
            about,
            abilities,
            until_your_next_end_step,
            until_your_turn_begins,
            until_end_of_turn,
            while_source,
            until_your_next_turn,
        } = args;

        if *until_your_next_end_step
            && (*until_your_turn_begins
                || *until_end_of_turn
                || *until_your_next_turn
                || *while_source
                || *about != Some(ObjRef::Noted)
                || abilities.len() != 1)
        {
            p("a permission until your next end step needs one rule on the noted cards and no other duration".into());
        }
        // (About "those cards": D-103, the cards of a permission to play them.)
        // D-2461. This exact mode remembers a spell on the stack.
        // The face validator also verifies the prevention it grants.
        if let Some(what) = about
            && self.mode.spell_damage_prevention().is_none()
        {
            self.obj(what, p);
        }
    }

    pub(super) fn single_attacker(&self, p: &mut dyn FnMut(String)) {
        if !self.mode.groups.is_empty()
            || self.mode.targets
                != [TargetFilter::Permanent(vec![
                    card_model::Selector::attacking_creature(),
                ])]
        {
            p("the instruction requires a target attacking creature".into());
        }
    }
}
