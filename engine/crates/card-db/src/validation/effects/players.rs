//! Player choices, life totals, designations and turns.

use super::{Amount, CardType, EffectCheck, PlayerRef, TargetFilter};

impl EffectCheck<'_> {
    pub(super) fn become_monarch(&self, who: &card_model::PlayerRef, p: &mut dyn FnMut(String)) {
        self.player(who, p);
        if who.may_refer_to_many() {
            p("the monarch must be one player".into());
        }
    }

    pub(super) fn exchange_life_totals(
        &self,
        rule: &card_model::LifeExchange,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        use card_model::LifeExchange;
        let valid = match rule {
            LifeExchange::Players | LifeExchange::TokenForDifference { .. } => {
                mode.targets == [TargetFilter::Player, TargetFilter::Player]
                    && matches!(
                        mode.groups.as_slice(),
                        [card_model::TargetGroup {
                            first: 0,
                            count: 2,
                            min: 2,
                            one_graveyard: false,
                            pair: None,
                            variable: None,
                            division: None
                        }]
                    )
            }
            LifeExchange::Opponent | LifeExchange::DrawForLoss => {
                mode.targets == [TargetFilter::Opponent] && mode.groups.is_empty()
            }
        };
        if !valid {
            p("life exchange requires two grouped players or a single opponent".into());
        }
    }

    pub(super) fn exchange_life_with_stat(
        &self,
        who: &card_model::PlayerRef,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        self.player(who, p);
        if !matches!(
            (who, mode.targets.as_slice()),
            (PlayerRef::You, [])
                | (
                    PlayerRef::Target(0),
                    [TargetFilter::Player | TargetFilter::Opponent]
                )
        ) || !mode.groups.is_empty()
        {
            p("life and characteristic exchange requires you or a single player target".into());
        }
    }

    pub(super) fn set_life(
        &self,
        who: &card_model::PlayerRef,
        a: &card_model::Amount,
        p: &mut dyn FnMut(String),
    ) {
        self.player(who, p);
        self.amount(a, p);
        let supported = match a {
            Amount::Fixed(n) => i32::try_from(*n).is_ok(),
            Amount::StartingLife
            | Amount::LibraryOf(PlayerRef::You)
            | Amount::CountersOnThis(_)
            | Amount::Count(_)
            | Amount::Among {
                what: card_model::Aggregate::TotalToughness,
                ..
            } => *who == PlayerRef::You,
            Amount::LifeAmong {
                players: card_model::Who::Any,
                ..
            } => *who == PlayerRef::Each,
            Amount::PerPlayer(inner) => {
                matches!(who, PlayerRef::Each | PlayerRef::EachOpponent)
                    && matches!(**inner, Amount::Count(_))
            }
            Amount::Calc(base, card_model::Calc::HalfUp | card_model::Calc::HalfDown) => {
                **base == Amount::StartingLife && *who == PlayerRef::You
            }
            Amount::Calc(base, card_model::Calc::Times(2)) => {
                **base == Amount::LifeOf(*who)
                    && matches!(
                        who,
                        PlayerRef::You | PlayerRef::Target(_) | PlayerRef::TriggeringController
                    )
            }
            _ => false,
        };
        if !supported {
            p("unsupported calculation for setting a life total".into());
        }
    }

    pub(super) fn extra_phases(
        &self,
        phase: &card_model::AddedPhase,
        after: &card_model::PhaseBoundary,
        count: &card_model::Amount,
        followed_by_main: &bool,
        p: &mut dyn FnMut(String),
    ) {
        use card_model::{AddedPhase, PhaseBoundary};
        if *followed_by_main && (*phase != AddedPhase::Combat || *count != Amount::Fixed(1)) {
            p("a following main phase needs one additional combat".into());
        }
        if !matches!(
            (phase, after),
            (AddedPhase::Beginning, PhaseBoundary::Main)
                | (
                    AddedPhase::Upkeep,
                    PhaseBoundary::Combat
                        | PhaseBoundary::Upkeep
                        | PhaseBoundary::CurrentBeginningStep
                )
                | (AddedPhase::End, PhaseBoundary::FirstEnd)
                | (AddedPhase::LandCombat, PhaseBoundary::Combat)
                | (
                    AddedPhase::Combat,
                    PhaseBoundary::Combat
                        | PhaseBoundary::FirstCombat
                        | PhaseBoundary::Main
                        | PhaseBoundary::SecondMain
                )
        ) {
            p("unsupported phase boundary".into());
        }
        self.amount(count, p);
    }

    pub(super) fn win_game(&self, who: &card_model::PlayerRef, p: &mut dyn FnMut(String)) {
        if who.may_refer_to_many() {
            p("a win instruction needs a single player".into());
        }
        self.player(who, p)
    }

    pub(super) fn each_may_choose(
        &self,
        choice: &card_model::PermanentChoice,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        if !mode.targets.is_empty() {
            p("choices on resolution must be untargeted".into());
        }
        match choice {
            card_model::PermanentChoice::ExileOpposing { .. } => {}
            card_model::PermanentChoice::DestroyOthers(types)
            | card_model::PermanentChoice::MustDestroyOthers(types) => {
                if types.is_empty()
                    || types.iter().enumerate().any(|(i, t)| {
                        types[..i].contains(t)
                            || !card_model::KeepByType::PERMANENT_TYPES.contains(t)
                    })
                {
                    p("expected distinct permanent types".into());
                }
            }
            card_model::PermanentChoice::CountersWithProtection { count, .. }
            | card_model::PermanentChoice::CountersWithAttackRestriction { count, .. }
            | card_model::PermanentChoice::PutCounters { count, .. } => {
                if *count == 0 {
                    p("a counter placement needs a positive amount".into());
                }
            }
        }
    }

    pub(super) fn keep_some(&self, spec: &card_model::KeepSome, p: &mut dyn FnMut(String)) {
        if spec.cards == card_model::SurvivorPool::CreaturesByPower {
            if !spec.each || !spec.up_to || spec.rest != card_model::RemainingAction::Sacrifice {
                p("a total power limit requires each player to sacrifice the rest".into());
            }
        } else if spec.count == 0
            || (spec.rest == card_model::RemainingAction::EventPlayerSacrifice
                && (!spec.each || !spec.up_to))
            || !spec.each && (!spec.up_to || spec.rest != card_model::RemainingAction::Destroy)
        {
            p("unsupported choice of survivors".into());
        }
    }

    pub(super) fn keep_by_type(&self, spec: &card_model::KeepByType, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if spec.kinds.is_empty()
            || spec.kinds.iter().enumerate().any(|(i, t)| {
                spec.kinds[..i].contains(t) || !card_model::KeepByType::PERMANENT_TYPES.contains(t)
            })
            || spec.sacrifice_only.is_some_and(|kind| {
                !spec.choose_for_all
                    || spec.spare_lands
                    || spec.kinds != [kind]
                    || kind != CardType::Creature
            })
            || spec.spare_shared_creatures && spec.sacrifice_only != Some(CardType::Creature)
            || spec.opponents_only && spec.choose_for_all
            || spec.nonland_choices && !spec.spare_lands
            || !mode.targets.is_empty()
        {
            p(
                "keeping one of each type needs distinct permanent types and a consistent choice"
                    .into(),
            );
        }
    }
}
