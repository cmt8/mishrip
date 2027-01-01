//! Branches, repeated instructions and values carried into a continuation.

use super::{
    Amount, Effect, EffectCheck, ObjRef, PlayerRef, TargetFilter, TargetRef, chapter_exile,
    check_effect, emblem_exile, exiled_distinct_lands, exiled_graveyard_group,
    exiled_graveyard_target, exiled_land_target, exiled_opponent_top, exiled_permanents,
    linked_graveyard_choice, matching_land_search, mixed_exiles, opponents_exile_creatures,
    optional_graveyard_exile, random_graveyard_exile, selector, temporary_attack_exile,
    temporary_player_exile,
};

impl EffectCheck<'_> {
    pub(super) fn measure_excess(
        &self,
        damage: &card_model::Effect,
        only: &Option<u8>,
        p: &mut dyn FnMut(String),
    ) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        let recipient = match damage {
            Effect::DealDamage {
                to: TargetRef::Target(i),
                by: card_model::DamageBy::This | card_model::DamageBy::Target(_),
                ..
            } => Some(*i),
            Effect::Fight {
                first: ObjRef::Target(_),
                second: ObjRef::Target(i),
            } => Some(*i),
            _ => None,
        };
        if recipient.is_none() || (only.is_some() && recipient != *only) {
            p("excess damage needs a single damage instruction and its recipient".into());
        } else {
            check_effect(damage, mode, has_x, bound, p);
        }
    }

    pub(super) fn join_forces(&self, p: &mut dyn FnMut(String)) {
        let Self { mode, has_x, .. } = *self;
        if has_x
            || !mode.targets.is_empty()
            || !mode.groups.is_empty()
            || !matches!(&mode.effect,Effect::Seq(v) if matches!(v.as_slice(),[Effect::JoinForces,_]))
        {
            p("mana contributions require one following untargeted effect and their own X".into());
        }
    }

    pub(super) fn choose_commander_mana_value(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if !mode.targets.is_empty()
            || !mode.groups.is_empty()
            || !matches!(&mode.effect,Effect::Seq(v)
                if matches!(v.as_slice(),[Effect::ChooseCommanderManaValue,Effect::Draw{who:PlayerRef::You,amount:Amount::X},Effect::LoseLife{who:PlayerRef::You,amount:Amount::X}]))
        {
            p("a commander value must be chosen before the untargeted draw and life loss".into());
        }
    }

    pub(super) fn target_owner_discovers(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if !mode.groups.is_empty()
            || !matches!(
                mode.targets.as_slice(),
                [TargetFilter::Creature | TargetFilter::Permanent(_)]
            )
            || !matches!(&mode.effect, Effect::Seq(parts)
                    if matches!(parts.as_slice(),[
                        Effect::PutInto {what:ObjRef::Target(0),to:card_model::CardDest::LibraryTop,
                            shuffle:true,below:0,..},
                        Effect::TargetOwnerDiscovers]))
        {
            p("the owner may discover only after shuffling the single targeted permanent".into());
        }
    }

    pub(super) fn proliferate_times(&self, a: &card_model::Amount, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        // D-1750. Only the cards taken into the battlefield may
        // contribute to this difference, never the remainder.
        let shortfall = matches!(a, Amount::Calc(base, card_model::Calc::From(n))
                if *n > 0 && matches!(base.as_ref(), Amount::Noted(cards) if cards.is_empty())
                && matches!(&mode.effect, Effect::Seq(v)
                    if matches!(v.as_slice(), [Effect::Note(dig), last]
                        if last == e && matches!(dig.as_ref(), Effect::Dig {
                            who: PlayerRef::You,
                            to: card_model::CardDest::Battlefield { .. },
                            take: card_model::Take::UpTo(limit),
                            note_revealed: false, ..
                        } if limit == n))));
        if !matches!(a, Amount::X | Amount::Count(_)) && !shortfall {
            p("a proliferation count must be X, a count of permanents or an unfilled optional dig limit".into());
        }
        self.amount(a, p);
    }

    pub(super) fn remove_chosen_for_result(
        &self,
        what: &card_model::Selector,
        exile_owner: &Option<card_model::PlayerRef>,
        then: &card_model::Effect,
        p: &mut dyn FnMut(String),
    ) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        if let Some(owner) = exile_owner {
            if *owner != PlayerRef::TriggeringPlayer || *what != card_model::Selector::default() {
                p("a marked exile choice needs the event player and no other filters".into());
            }
            self.player(owner, p);
        }
        if bound.is_some() {
            p("a chosen removal result needs its own continuation".into());
        }
        selector(what, p);
        check_effect(
            then,
            mode,
            has_x,
            Some(card_model::Outcome::CountersRemoved),
            p,
        );
    }

    pub(super) fn remove_for_result(
        &self,
        from: &card_model::ObjRef,
        // A fixed quantity, whether removed or retained.
        count: Option<u32>,
        then: &card_model::Effect,
        p: &mut dyn FnMut(String),
    ) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        if bound.is_some() || count == Some(0) || !matches!(from, ObjRef::This | ObjRef::Target(_))
        {
            p(
                "a removal result needs one permanent, a positive count and its own continuation"
                    .into(),
            );
        }
        self.obj(from, p);
        check_effect(
            then,
            mode,
            has_x,
            Some(card_model::Outcome::CountersRemoved),
            p,
        );
    }

    pub(super) fn unless_tap_entrant(
        &self,
        unpaid: &card_model::Effect,
        p: &mut dyn FnMut(String),
    ) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        if !matches!(
            unpaid,
            Effect::GainLife {
                who: PlayerRef::You,
                amount: Amount::Fixed(_)
            } | Effect::CreateToken {
                who: PlayerRef::You,
                count: Amount::Fixed(_),
                ..
            }
        ) {
            p("unsupported instruction following an entrant tap choice".into());
        }
        check_effect(unpaid, mode, has_x, bound, p);
    }

    pub(super) fn player_may(
        &self,
        who: &card_model::PlayerRef,
        effect: &card_model::Effect,
        p: &mut dyn FnMut(String),
    ) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        match who {
            group if group.may_refer_to_many() => p("one player decides a \"may\"".into()),
            // That is `May`.
            PlayerRef::You => p("PlayerMay by you: write May".into()),
            other => self.player(other, p),
        }
        check_effect(effect, mode, has_x, bound, p);
    }

    pub(super) fn imprint(&self, inner: &card_model::Effect, p: &mut dyn FnMut(String)) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        if !matches!(
            inner,
            Effect::ChooseCards {
                who: PlayerRef::You,
                from: card_model::CardZone::Hand,
                to: card_model::CardDest::Exile,
                by: card_model::Picker::Owner,
                shown: card_model::HandShown::No,
                count: Amount::Fixed(1),
                must: true,
                reveal: false,
                shuffle: false,
                optional: false,
                share_land_type: false,
                selection: None,
                from_all: false,
                gain_control: false,
                ..
            }
        ) && !matches!(
            inner,
            Effect::Exile {
                what: ObjRef::DiscardedCard | ObjRef::EventGraveyardCard
            }
        ) && !chapter_exile(mode, inner)
            && !random_graveyard_exile(inner, PlayerRef::You)
            && !linked_graveyard_choice(mode, inner)
            && !crate::validation::links::permanent_from_own_graveyard(inner)
            && !opponents_exile_creatures(mode, inner)
            && !exiled_graveyard_target(mode, inner)
            && !optional_graveyard_exile(mode, inner)
            && !exiled_graveyard_group(mode, inner)
            && !mixed_exiles(mode, inner)
            && !(matches!(inner, Effect::Seq(_))
                && mode == &card_model::Mode::opponent_exiles_in_sequence())
            && !exiled_distinct_lands(mode, inner)
            && !exiled_land_target(mode, inner)
            && !crate::validation::links::exiled_opposing_spell(mode, inner)
            && !exiled_opponent_top(mode, inner)
            && !temporary_attack_exile(mode, inner)
            && !emblem_exile(mode, inner)
            && *inner != Effect::temporary_hand_exile()
            && *inner != Effect::opponents_exile_from_hand()
            && !temporary_player_exile(mode, inner)
            && !exiled_permanents(mode, inner)
        {
            p("expected an exile instruction with a matching link".into());
        }
        check_effect(inner, mode, has_x, bound, p);
    }

    pub(super) fn note(&self, inner: &card_model::Effect, p: &mut dyn FnMut(String)) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        let mut inner = (*inner).clone();
        match &mut inner {
            Effect::Note(_) => p("a noted instruction inside a noted instruction".into()),
            Effect::Seq(_)
            | Effect::ReturnOneDealer(_)
            | Effect::PayTargetEnergy(_)
            | Effect::May(_)
            | Effect::PlayerMay { .. }
            | Effect::If { .. }
            | Effect::Clash { .. }
            | Effect::IfElse { .. }
            | Effect::RollDice(_)
            | Effect::FlipCoin { .. }
            | Effect::FlipUntilStop(_)
            | Effect::ChooseCoinCount { .. }
            | Effect::ChooseOne { .. }
            | Effect::IfDone { .. }
            | Effect::SurveilForResult { .. }
            | Effect::RemoveForResult { .. }
            | Effect::RemoveAllButForResult { .. }
            | Effect::RemoveAmongForResult { .. }
            | Effect::RemoveChosenForResult { .. }
            | Effect::Pay { .. } => p("only a single instruction is noted".into()),
            // In-place choices are consumed by an exact follow-up.
            Effect::ChooseCards { from, to, .. } if *to == card_model::CardDest::Stay => {
                if *from != card_model::CardZone::Library
                    && mode.chosen_graveyard_spell().is_none()
                    && !(*from == card_model::CardZone::Battlefield
                        && mode.targets.is_empty()
                        && mode.groups.is_empty()
                        && matches!(&mode.effect,Effect::Seq(v) if matches!(v.as_slice(),
                            [Effect::DamageEach{..},Effect::If{then,..}] if then.opposing_destruction_choices().is_some())))
                    && mode.effect.defender_reanimate_type().is_none()
                    && !matching_land_search(mode)
                {
                    p("unsupported choice leaving cards in place".into());
                }
                *to = card_model::CardDest::Hand;
            }
            // What it takes is told from the rest by where it goes; taken cards left
            // in the library aren't moved at all.
            Effect::Dig { to, rest, .. } => {
                use card_model::CardDest as D;
                let library = |d: &D| matches!(d, D::LibraryTop | D::LibraryBottom);
                if library(to) || to == rest {
                    p(
                        "a noted Dig must take its cards out of the library, apart from \
                           the rest"
                            .into(),
                    )
                }
            }
            _ => {}
        }
        check_effect(&inner, mode, has_x, bound, p)
    }

    pub(super) fn choose_one(
        &self,
        who: &card_model::PlayerRef,
        options: &[card_model::Effect],
        p: &mut dyn FnMut(String),
    ) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        match who {
            group if group.may_refer_to_many() => {
                p("a choice on resolution is made by one player".into())
            }
            other => self.player(other, p),
        }
        if options.len() < 2 {
            p("a choice needs two options".into());
        }
        for o in options {
            check_effect(o, mode, has_x, bound, p);
        }
    }

    pub(super) fn divide_x_evenly(&self, p: &mut dyn FnMut(String)) {
        let Self { e, mode, has_x, .. } = *self;
        if !has_x
            || mode.effect != *e
            || mode.targets != [TargetFilter::AnyTarget]
            || mode.variable_targets() != Some(card_model::VariableTargets::AnyNumber)
        {
            p(
                "an automatic damage division needs an announced X and any number of targets"
                    .into(),
            );
        }
    }

    pub(super) fn divide(&self, first: &u8, p: &mut dyn FnMut(String)) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        match mode
            .groups
            .iter()
            .find(|g| g.first == *first)
            .and_then(|g| g.division)
        {
            // All slots use the same filter (checked above).
            Some(d) => check_effect(&d.kind.share(*first, 1), mode, has_x, bound, p),
            None => p(format!(
                "Divide needs a divided target group starting at {first}"
            )),
        }
    }

    pub(super) fn each_target(&self, x: &card_model::Effect, p: &mut dyn FnMut(String)) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        if matches!(x, Effect::May(_))
            && (mode.variable_targets()
                != Some(card_model::VariableTargets::PerOpponent { required: false })
                || !matches!(
                    mode.targets.as_slice(),
                    [TargetFilter::CardInGraveyard {
                        whose: card_model::Who::Opponent,
                        ..
                    }]
                ))
        {
            p("each optional return needs one optional card in each opponent's graveyard".into());
        }
        if matches!(
            x,
            Effect::PutInto {
                to: card_model::CardDest::Battlefield { .. },
                ..
            }
        ) && !match mode.variable_targets() {
            Some(card_model::VariableTargets::AnyNumber) => mode.damage_before_graveyard_return(),
            Some(card_model::VariableTargets::TotalManaValue { .. }) => {
                x.controlled_target_return()
            }
            Some(card_model::VariableTargets::PerPlayer) => {
                mode.targets == [TargetFilter::graveyard_creature()]
                    && x.controlled_return_entry().is_some()
            }
            _ => false,
        } {
            p("controlled returns need a supported graveyard target group".into());
        }
        if x.grouped_library_target()
            && (mode.variable_targets() != Some(card_model::VariableTargets::AnyNumber)
                || !matches!(
                    mode.targets.as_slice(),
                    [TargetFilter::CardInGraveyard {
                        whose: card_model::Who::You,
                        ..
                    }]
                ))
        {
            p("a grouped library move requires any number of targets from your graveyard".into());
        }
        if x.repeated_slot().is_none_or(|slot| {
            mode.variable_at(slot)
                .is_none_or(|(first, _)| first != slot)
        }) {
            p("EachTarget needs one supported instruction and a variable group".into());
        }
        check_effect(x, mode, has_x, bound, p);
    }

    pub(super) fn together(&self, v: &[card_model::Effect], p: &mut dyn FnMut(String)) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        for x in v {
            if matches!(
                x,
                Effect::Seq(_)
                    | Effect::ReturnOneDealer(_)
                    | Effect::PayTargetEnergy(_)
                    | Effect::May(_)
                    | Effect::PlayerMay { .. }
                    | Effect::IfDone { .. }
                    | Effect::SurveilForResult { .. }
                    | Effect::RemoveForResult { .. }
                    | Effect::RemoveAllButForResult { .. }
                    | Effect::RemoveAmongForResult { .. }
                    | Effect::RemoveChosenForResult { .. }
                    | Effect::Together(_)
                    | Effect::ShuffleHandAndGraveyard { .. }
                    | Effect::Investigate { .. }
                    | Effect::SetX(_)
            ) {
                p("Together holds single instructions only".into());
            }
            check_effect(x, mode, has_x, bound, p);
        }
    }

    pub(super) fn opponents_choose(
        &self,
        choices: &card_model::OpponentChoices,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        let words = choices.words();
        if !(2..=usize::from(u8::MAX)).contains(&words.len())
            || words.iter().enumerate().any(|(i, w)| {
                w.is_empty()
                    || !w.chars().all(|c| c.is_ascii_alphabetic())
                    || words[..i].iter().any(|old| w.eq_ignore_ascii_case(old))
            })
            || !mode.targets.is_empty()
        {
            p("an untargeted opponent choice requires distinct words".into());
        }
        if let card_model::OpponentChoices::SecretDamage {
            unanimous, split, ..
        } = choices
            && (*split == 0 || unanimous.contains(&0))
        {
            p("secret choice damage needs positive amounts".into());
        }
    }
}
