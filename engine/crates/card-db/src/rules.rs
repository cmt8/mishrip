//! D-2528. Structural queries for card validation. Keep the traversal
//! independent of Debug, Serde, literal names and token keys.
#[derive(Default)]
pub(super) struct Rules<'a>(Vec<Node<'a>>);

impl<'a> Rules<'a> {
    pub(super) fn of(input: &'a (impl Walk + ?Sized)) -> Self {
        let mut rules = Self::default();
        input.visit(&mut rules);
        rules
    }

    pub(super) fn face(card: &'a card_model::CardDef) -> Self {
        let mut rules = Self::of(&card.abilities);
        card.granted.visit(&mut rules);
        rules
    }

    pub(super) fn all<T: Kind + 'a>(&self) -> impl Iterator<Item = &'a T> + '_ {
        self.0.iter().copied().filter_map(T::get)
    }

    pub(super) fn has<T: Kind + 'a>(&self, predicate: impl FnMut(&T) -> bool) -> bool {
        self.all::<T>().any(predicate)
    }

    pub(super) fn count<T: Kind + 'a>(&self, mut predicate: impl FnMut(&T) -> bool) -> usize {
        self.all::<T>().filter(|x| predicate(x)).count()
    }
}

pub(super) trait Kind {
    fn get(node: Node<'_>) -> Option<&Self>;
}

pub(super) trait Walk {
    fn visit<'a>(&'a self, out: &mut Rules<'a>);
}

macro_rules! leaves {
    ($($ty:ty),*) => {$(
        impl Walk for $ty {
            fn visit<'a>(&'a self,_:&mut Rules<'a>) {}
        }
    )*};
}

leaves!(
    String,
    bool,
    u8,
    u16,
    u32,
    u64,
    i8,
    i16,
    i32,
    i64,
    usize,
    std::num::NonZeroU32,
    card_model::deck::CompanionRequirement
);

impl<T: Walk> Walk for Box<T> {
    fn visit<'a>(&'a self, out: &mut Rules<'a>) {
        (**self).visit(out);
    }
}
impl<T: Walk> Walk for Option<T> {
    fn visit<'a>(&'a self, out: &mut Rules<'a>) {
        if let Some(value) = self {
            value.visit(out);
        }
    }
}
impl<T: Walk> Walk for [T] {
    fn visit<'a>(&'a self, out: &mut Rules<'a>) {
        for value in self {
            value.visit(out);
        }
    }
}
impl<T: Walk> Walk for Vec<T> {
    fn visit<'a>(&'a self, out: &mut Rules<'a>) {
        self.as_slice().visit(out);
    }
}
impl<T: Walk, const N: usize> Walk for [T; N] {
    fn visit<'a>(&'a self, out: &mut Rules<'a>) {
        self.as_slice().visit(out);
    }
}
impl<T: Walk, U: Walk> Walk for (T, U) {
    fn visit<'a>(&'a self, out: &mut Rules<'a>) {
        self.0.visit(out);
        self.1.visit(out);
    }
}
impl<T: Walk, U: Walk, V: Walk> Walk for (T, U, V) {
    fn visit<'a>(&'a self, out: &mut Rules<'a>) {
        self.0.visit(out);
        self.1.visit(out);
        self.2.visit(out);
    }
}

include!(concat!(env!("OUT_DIR"), "/rule_walk.rs"));
use card_model as cm;
impl Rules<'_> {
    pub(super) fn uses_remembered(&self) -> bool {
        self.has(|item| matches!(item, cm::ZoneSpell::RememberedGraveyardCard))
            || self.has(|item| matches!(item, cm::ObjFilter::Remembered))
            || self.has(|item| matches!(item, cm::Affected::Remembered))
            || self.has(|item| matches!(item, cm::DamageRedirect::Remembered))
            || self.has(|item| matches!(item, cm::Trigger::CastRememberedCard))
            || self.has(|item| {
                matches!(
                    item,
                    cm::DamageTo::RememberedPlayer | cm::DamageTo::RememberedPlayerOrPermanents
                )
            })
            || self.has(|item| matches!(item, cm::DrawCondition::NextOfRemembered))
            || self.has(|item| {
                matches!(
                    item,
                    cm::Replaces::RememberedLeaves
                        | cm::Replaces::RememberedDies
                        | cm::Replaces::RememberedSpellToGraveyard
                        | cm::Replaces::RememberedEnters { .. }
                        | cm::Replaces::RememberedDamagedDies { .. }
                )
            })
            || self.has(|item| matches!(item, cm::ReplaceWith::EntersAsRememberedCopy))
    }
    pub(super) fn noted_references(&self) -> usize {
        self.count(|item| {
            matches!(
                item,
                cm::Effect::PlotNoted
                    | cm::Effect::OwnerCastNoted { .. }
                    | cm::Effect::AttachNotedEquipment(..)
            )
        }) + self.count(|item| matches!(item, cm::ObjRef::Noted))
            + self.count(|item| {
                matches!(
                    item,
                    cm::Amount::Noted(..)
                        | cm::Amount::NotedTotal(..)
                        | cm::Amount::YourSacrificedToughness
                        | cm::Amount::NotedMostOfOnePlayer
                        | cm::Amount::NotedExiledPermanents
                        | cm::Amount::NotedInGraveyard(..)
                )
            })
            + self.count(|item| {
                matches!(
                    item,
                    cm::PlayerRef::NotedControllers | cm::PlayerRef::NotNotedControllers
                )
            })
    }
    pub(super) fn uses_triggering_player(&self) -> bool {
        self.has(|item| matches!(item, cm::ManifestMode::TriggeringPlayerLibrary))
            || self.has(|item| matches!(item, cm::CombatRelation::ControlledByTriggeringPlayer))
            || self.has(|item| {
                matches!(
                    item,
                    cm::Condition::TriggeringPlayerCount { .. }
                        | cm::Condition::TriggeringPlayerControlsMore(..)
                        | cm::Condition::TriggeringPlayerNotActive
                        | cm::Condition::TriggeringPlayerOwnsMarkedExile { .. }
                        | cm::Condition::TriggeringPlayerMost(..)
                        | cm::Condition::TriggeringPlayerLifeAtMost(..)
                )
            })
            || self.has(|item| {
                matches!(
                    item,
                    cm::Effect::TriggeringPlayerSacrifices
                        | cm::Effect::GiveControlToTriggeringPlayer
                        | cm::Effect::TriggeringPlayerPutsCounters { .. }
                        | cm::Effect::LendToTriggeringPlayer
                        | cm::Effect::TapTriggeringPlayersGroup(..)
                )
            })
            || self.has(|item| {
                matches!(
                    item,
                    cm::PlayerRef::TriggeringPlayer | cm::PlayerRef::YouAndTriggeringPlayer
                )
            })
            || self.has(|item| {
                matches!(
                    item,
                    cm::Amount::TriggeringPlayerSpellCount
                        | cm::Amount::TriggeringPlayerLifeShortfall(..)
                        | cm::Amount::TriggeringPlayerCounters(..)
                )
            })
    }
    pub(super) fn uses_triggering_amount(&self) -> bool {
        self.has(|item| matches!(item, cm::VariableTargets::UpToTriggeringAmount))
            || self.has(|item| matches!(item, cm::TargetManaLimit::TriggeringAmount))
            || self.has(|item| matches!(item, cm::Amount::TriggeringAmount))
    }
    pub(super) fn uses_per_player(&self) -> bool {
        self.has(|item| matches!(item, cm::VariableTargets::PerPlayer))
            || self.has(|item| matches!(item, cm::Amount::PerPlayer(..)))
    }
    pub(super) fn moves_resolving_spell(&self) -> bool {
        self.has(|item| {
            matches!(
                item,
                cm::Effect::ThisSpellTo { .. }
                    | cm::Effect::ExileResolvingSpell
                    | cm::Effect::ThisSpellToLibrary { .. }
                    | cm::Effect::ThisSpellToExileWithTime(..)
                    | cm::Effect::ThisSpellToTransformed { .. }
            )
        })
    }
    pub(super) fn matches_source(&self) -> bool {
        self.has(|item| {
            matches!(
                item,
                cm::ObjFilter::ThisMatching(..) | cm::ObjFilter::ThisMatchingOr { .. }
            )
        })
    }
    pub(super) fn adds_mana(&self) -> bool {
        self.has(|item| {
            matches!(
                item,
                cm::Effect::AddMana { .. }
                    | cm::Effect::AddManaOf { .. }
                    | cm::Effect::AddManaCombination { .. }
            )
        })
    }
    pub(super) fn uses_host(&self) -> bool {
        self.has(|item| matches!(item, cm::ObjFilter::Host))
            || self.has(|item| matches!(item, cm::ObjRef::Host))
            || self.has(|item| matches!(item, cm::AttachmentFilter::Host))
            || self.has(|item| matches!(item, cm::DamageRedirect::Host))
            || self.has(|item| matches!(item, cm::TargetFilter::AnyExceptHost))
            || self.has(|item| matches!(item, cm::Amount::TappedByHostController(_)))
            || self.has(|item| {
                matches!(
                    item,
                    cm::Effect::PayToCopyHost { .. } | cm::Effect::ReturnAttachedToHost
                )
            })
    }

    pub(super) fn source_relative_event(&self) -> bool {
        self.has(|item| {
            matches!(
                item,
                cm::ObjFilter::This
                    | cm::ObjFilter::ThisOr(..)
                    | cm::ObjFilter::ThisMatching(..)
                    | cm::ObjFilter::ThisMatchingOr { .. }
            )
        }) || self.has(|item| matches!(item, cm::ObjRef::This | cm::ObjRef::ThisCard))
            || self.has(|item| matches!(item, cm::DamageBy::This | cm::DamageBy::ThisWithExcess))
            || self.uses_host()
            || self.has(|item| matches!(item, cm::CastTarget::This))
            || self.has(|item| matches!(item, cm::DamageTest::ReceivedFromThis))
            || self.has(|item| matches!(item, cm::PriorAttacker::This))
            || self.has(|item| {
                matches!(
                    item,
                    cm::Trigger::CastThis
                        | cm::Trigger::CastThisKicked(..)
                        | cm::Trigger::CastThisKicker(..)
                        | cm::Trigger::CastThisSacrificed
                        | cm::Trigger::ExertedByThisCost
                        | cm::Trigger::TapThisForMana
                        | cm::Trigger::EntersNotByThisAbility(..)
                        | cm::Trigger::UnlockThisDoor
                        | cm::Trigger::CastThisCasualty
                        | cm::Trigger::FirstTapThisTurn(..)
                        | cm::Trigger::FirstTargetThisTurn { .. }
                        | cm::Trigger::CastThisReplicate
                        | cm::Trigger::BlocksOrBecomesBlockedByThis(..)
                        | cm::Trigger::CounterRemovedFromThis(..)
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::Rules;
    use crate::{Strictness, validate};
    use card_model::*;

    fn script(ability: AbilityDef, ty: CardType) -> CardScript {
        CardScript {
            verified: true,
            tests: vec!["structural validation".into()],
            card: CardDef {
                name: "Test Map".into(),
                mana_cost: Some(ManaCost {
                    symbols: vec![ManaSymbol::Generic(1)],
                }),
                card_types: vec![ty],
                abilities: vec![ability],
                ..CardDef::default()
            },
        }
    }

    fn named(name: &str, effect: ContinuousEffect) -> AbilityDef {
        AbilityDef::Static {
            affected: Affected::All(Selector {
                types: vec![CardType::Creature],
                names: vec![name.into()],
                ..Selector::default()
            }),
            effects: vec![effect],
            only_if: None,
        }
    }

    #[test]
    fn names_cannot_invent_links_or_require_trigger_context() {
        for label in [
            "Test ExileLinkedPrivateTop",
            "Test Hideaway(",
            "Test NoteActivationMana",
            "Test GrantFlashback { ability: 91,",
            "Test DelayedTrigger { ability: 54,",
            "Test TriggeringCard",
            "Test ThisCard",
            "Test ChosenColor",
            "Test GrantAbilities([8])",
        ] {
            let s = script(
                named(label, ContinuousEffect::ModifyPT(1, 1)),
                CardType::Artifact,
            );
            assert_eq!(
                validate(&s, Strictness::Strict),
                Vec::<String>::new(),
                "{label}"
            );
        }
    }

    #[test]
    fn references_come_from_the_enclosing_ability_including_quoted_abilities() {
        let mut s = script(
            named("GrantAbilities([0])", ContinuousEffect::ModifyPT(2, 0)),
            CardType::Artifact,
        );
        s.card.granted.push(named(
            "Test Map",
            ContinuousEffect::GrantAbilities(vec![31, 31]),
        ));
        let grants = |e: &ContinuousEffect| matches!(e, ContinuousEffect::GrantAbilities(_));
        let printed = Rules::of(&s.card.abilities);
        assert!(!printed.has(grants));
        assert_eq!(Rules::face(&s.card).count(grants), 1);
        let issues = validate(&s, Strictness::Strict);
        assert_eq!(
            issues
                .iter()
                .filter(|v| v.as_str() == "no granted ability 31")
                .count(),
            2,
            "{issues:?}"
        );
        assert!(!issues.iter().any(|v| v == "no granted ability 0"));
    }

    #[test]
    fn nested_effects_keep_their_own_numeric_references() {
        let effect = Effect::May(Box::new(Effect::Seq(vec![
            Effect::Emblem {
                abilities: vec![7, 42],
            },
            Effect::DelayedTrigger {
                ability: u16::MAX,
                window: DelayWindow::Next,
                player: None,
                amount: None,
                objects: None,
                one: false,
                every_time: false,
            },
        ])));
        let s = script(
            AbilityDef::Spell(Body::Effect(Mode {
                effect,
                groups: vec![],
                targets: vec![],
            })),
            CardType::Instant,
        );
        let issues = validate(&s, Strictness::Strict);
        for expected in [
            "no granted ability 7 for an emblem",
            "no granted ability 42 for an emblem",
            "no granted ability 65535 for a delayed trigger",
        ] {
            assert!(
                issues.iter().any(|issue| issue == expected),
                "{expected} in {issues:?}"
            );
        }
    }
}
