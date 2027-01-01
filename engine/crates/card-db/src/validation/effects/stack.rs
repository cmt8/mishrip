//! Stack objects, counters, delayed triggers and spell copies.

use super::{Amount, CardType, Effect, EffectCheck, ObjRef, PlayerRef, TargetFilter, TargetRef};

pub(super) struct DelayedTrigger<'a> {
    pub(super) who: &'a Option<card_model::PlayerRef>,
    pub(super) a: &'a Option<card_model::Amount>,
    pub(super) objects: &'a Option<card_model::ObjRef>,
    pub(super) window: &'a card_model::DelayWindow,
    pub(super) one: &'a bool,
    pub(super) every_time: &'a bool,
}

impl EffectCheck<'_> {
    pub(super) fn counter_to(
        &self,
        what: &card_model::TargetRef,
        to: &card_model::CardDest,
        p: &mut dyn FnMut(String),
    ) {
        if !matches!(
            self.slot(what),
            Some(TargetFilter::Spell | TargetFilter::SpellMatching(_))
        ) || !matches!(
            to,
            card_model::CardDest::Exile
                | card_model::CardDest::Hand
                | card_model::CardDest::LibraryTop
                | card_model::CardDest::LibraryBottom
        ) {
            p(
                "a counter destination needs one spell and a fixed, nonbattlefield destination"
                    .into(),
            );
        }
    }

    pub(super) fn counter_with_commander_bonus(
        &self,
        scry: &u32,
        draw: &u32,
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        if mode.targets != [TargetFilter::Spell]
            || !mode.groups.is_empty()
            || &mode.effect != e
            || *scry == 0
            || *draw == 0
        {
            p(
                "a commander-target bonus needs one spell and positive scry and draw amounts"
                    .into(),
            );
        }
    }

    pub(super) fn exchange_spell_and_creature(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        let filter = card_model::Selector {
            not_types: vec![CardType::Creature],
            ..Default::default()
        };
        if mode.targets != [TargetFilter::SpellMatching(filter), TargetFilter::Creature]
            || !mode.groups.is_empty()
            || mode.effect != Effect::ExchangeSpellAndCreature
        {
            p("a targeted exchange needs a noncreature spell and a creature".into());
        }
    }

    pub(super) fn counter_stack(&self, count: &bool, p: &mut dyn FnMut(String)) {
        let Self { e, mode, has_x, .. } = *self;
        let paired = matches!(&mode.effect, Effect::Seq(v)
                if matches!(v.as_slice(),
                    [first, Effect::Draw { who: PlayerRef::You, amount: Amount::X }
                      | Effect::CreateToken { who: PlayerRef::You, count: Amount::X, .. }]
                    if first == e));
        if *count && (has_x || !mode.targets.is_empty() || !mode.groups.is_empty() || !paired) {
            p("a count of countered objects needs one untargeted follow-up and its own X".into());
        }
    }

    pub(super) fn copy_targeted_spells(&self, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        let instant_or_sorcery = card_model::Selector {
            types: vec![card_model::CardType::Instant, card_model::CardType::Sorcery],
            ..Default::default()
        };
        if mode.effect != *e
            || mode.variable_targets() != Some(card_model::VariableTargets::AnyNumber)
            || mode.targets != [TargetFilter::SpellMatching(instant_or_sorcery)]
            || !matches!(
                mode.groups.as_slice(),
                [card_model::TargetGroup { min: 0, .. }]
            )
        {
            p("copying a group requires any number of instant or sorcery spell targets".into());
        }
    }

    pub(super) fn copy_spell(
        &self,
        what: &card_model::ObjRef,
        a: &card_model::Amount,
        copier: &Option<card_model::PlayerRef>,
        p: &mut dyn FnMut(String),
    ) {
        if let Some(who) = copier {
            match who {
                PlayerRef::ControllerOf(_)
                | PlayerRef::TargetOrController(_)
                | PlayerRef::Target(_)
                | PlayerRef::TriggeringPlayer => self.player(who, p),
                PlayerRef::ExceptCaster if self.mode.effect.copies_for_other_players() => {}
                _ => p("a spell copy must have a single controller".into()),
            }
        }
        self.amount(a, p);
        match what {
            ObjRef::Target(i) => match self.slot(&TargetRef::Target(*i)) {
                Some(
                    TargetFilter::Spell
                    | TargetFilter::SpellMatching(_)
                    | TargetFilter::OnStack { .. }
                    | TargetFilter::AbilityOnStack { .. }
                    | TargetFilter::WithTargets
                    | TargetFilter::InstantSorceryOrAbility
                    | TargetFilter::YourAbilityFromColorless
                    | TargetFilter::YourAbilityFromOtherLegendaryNoncommander
                    | TargetFilter::YourAbilityFrom(_)
                    | TargetFilter::Targeting { .. },
                ) => {}
                other => p(format!(
                    "CopySpell needs a target on the stack, got {other:?}"
                )),
            },
            ObjRef::Triggering | ObjRef::This => {}
            other => p(format!("CopySpell of {other:?}")),
        }
    }

    pub(super) fn delayed_trigger(&self, args: DelayedTrigger<'_>, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        let DelayedTrigger {
            who,
            a,
            objects,
            window,
            one,
            every_time,
        } = args;

        if *window == card_model::DelayWindow::ThroughNextTurn
            && (*one
                || !*every_time
                || a.is_some()
                || objects.is_some()
                || !matches!(who, None | Some(PlayerRef::TriggeringPlayer)))
        {
            p("a watch through next turn requires a repeated trigger with a fixed player".into());
        }
        if *window == card_model::DelayWindow::ThisCombat
            && (!*one
                || !*every_time
                || who.is_some()
                || a.is_some()
                || *objects != Some(ObjRef::Target(0))
                || !mode.groups.is_empty()
                || mode.targets != [TargetFilter::Creature])
        {
            p("a repeated combat watch requires one target creature".into());
        }
        if *window == card_model::DelayWindow::ReflexiveEquipment
            && (who.is_some()
                || a.is_some()
                || *objects != Some(ObjRef::Noted)
                || *one
                || *every_time
                || !mode.targets.is_empty()
                || !matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.as_slice(),[
                    Effect::Note(first),
                    Effect::DelayedTrigger{window:card_model::DelayWindow::ReflexiveEquipment,..}
                ] if matches!(first.as_ref(),Effect::Dig{
                    who:PlayerRef::You, to:card_model::CardDest::Battlefield{..}, note_revealed:false, ..
                }))))
        {
            p(
                "an Equipment reflexive trigger remembers the successful entries from a look"
                    .into(),
            );
        }
        if *window == card_model::DelayWindow::ReflexiveSearch
            && (who.is_some()
                || a.is_some()
                || objects.is_some()
                || *one
                || *every_time
                || !mode.targets.is_empty()
                || !mode.groups.is_empty()
                || !matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.as_slice(),[
                    Effect::ChooseCards{who:PlayerRef::You,from:card_model::CardZone::Library,
                        by:card_model::Picker::Owner,from_all:false,search_also,..},
                    Effect::DelayedTrigger{window:card_model::DelayWindow::ReflexiveSearch,..}
                ] if search_also.is_empty())))
        {
            p("a search trigger follows a search of your own library".into());
        }
        if let card_model::DelayWindow::ReflexiveTokens { count, token } = window
            && (*count == 0
                || token.is_empty()
                || who.is_some()
                || a.is_some()
                || objects.is_some()
                || *one
                || *every_time)
        {
            p("a token creation trigger needs a positive group size and only its template".into());
        }
        if matches!(window, card_model::DelayWindow::ReflexiveCounter(_))
            && (who.is_some() || a.is_some() || objects.is_some() || *one || *every_time)
        {
            p("a counter placement trigger has no remembered objects or amount".into());
        }
        if *window == card_model::DelayWindow::CollectEvidenceX
            && (who.is_some()
                || a.is_some()
                || objects.is_some()
                || *one
                || *every_time
                || !mode.targets.is_empty()
                || !mode.groups.is_empty()
                || !matches!(&mode.effect,Effect::May(cost) if cost.as_ref()==self.e))
        {
            p("collect evidence X needs an optional payment before its reflexive trigger".into());
        }
        if let card_model::DelayWindow::PaidX(color) = window
            && (color.is_some_and(|c| c != card_model::Color::Red)
                || who.is_some()
                || a.is_some()
                || objects.is_some()
                || *one
                || *every_time)
        {
            p("a reflexive X payment carries only its paid amount".into());
        }
        if let Some(who) = who {
            match who {
                PlayerRef::Each | PlayerRef::EachOpponent => {
                    p("a delayed trigger remembers one player".into())
                }
                other => self.player(other, p),
            }
        }
        if let Some(a) = a {
            self.amount(a, p);
        }
    }
}
