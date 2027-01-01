//! Casting permissions, including the zones and restrictions they read.

use super::{
    Amount, CardType, Effect, EffectCheck, ObjRef, PlayerRef, TargetFilter, Who,
    chapter_spell_cards, random_graveyard_exile, selector,
};

impl EffectCheck<'_> {
    pub(super) fn plot_noted(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        // CR 400.7j. At most one card in the instruction's
        // local memory, publicly exiled by the preceding link.
        let valid = if let Effect::Seq(steps) = &mode.effect
            && let [Effect::Note(moved), Effect::PlotNoted] = steps.as_slice()
        {
            match moved.as_ref() {
                Effect::Exile {
                    what: ObjRef::Target(0),
                } => mode.targets == [TargetFilter::Spell] && mode.groups.is_empty(),
                Effect::ChooseCards {
                    who: PlayerRef::You,
                    from: card_model::CardZone::Hand,
                    to: card_model::CardDest::Exile,
                    count: Amount::Fixed(1),
                    ..
                }
                | Effect::Dig {
                    who: PlayerRef::You,
                    to: card_model::CardDest::Exile,
                    take: card_model::Take::UpTo(1) | card_model::Take::Exactly(1),
                    ..
                } => mode.targets.is_empty(),
                _ => false,
            }
        } else {
            false
        };
        if !valid {
            p("plot requires a single spell or a card exiled from your hand or library".into());
        }
    }

    pub(super) fn cast_other_exiled(&self, count: &u32, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if *count == 0
            || !mode.targets.is_empty()
            || !mode.groups.is_empty()
            || !matches!(mode.effect, Effect::CastOtherExiled(_))
        {
            p(
                "casting after an exclusion requires a standalone offer with a positive limit"
                    .into(),
            );
        }
    }

    pub(super) fn choose_exiled_for_play(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        let (steps, paid) = match &mode.effect {
            Effect::Pay {
                who: PlayerRef::You,
                paid,
                ..
            } => (paid.as_ref(), true),
            other => (other, false),
        };
        let (items, this_turn) = match steps {
            Effect::Seq(items) => match items.as_slice() {
                [
                    Effect::AddMana {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1..),
                        ..
                    },
                    rest @ ..,
                ] if !paid => (rest, true),
                other => (other, paid),
            },
            _ => (&[][..], false),
        };
        let valid = matches!(items,[
            Effect::Note(first),Effect::ChooseExiledForPlay,
            Effect::Lasting{abilities,about:Some(ObjRef::Noted),until_end_of_turn,
                until_your_next_turn,while_source:false,until_your_turn_begins:false,until_your_next_end_step:false}
        ] if *until_end_of_turn==this_turn && *until_your_next_turn!=this_turn && abilities.len()==1
            && match first.as_ref(){
                Effect::ExileTop{who:PlayerRef::You,count:Amount::Fixed(1..)}=>mode.targets.is_empty(),
                Effect::ExileTop{who:PlayerRef::Target(0),count:Amount::Fixed(1..)}=>!this_turn && mode.targets==[TargetFilter::Opponent],
                _=>false,
            });
        if !valid || !mode.groups.is_empty() {
            p(
                "expected one choice between exiling the top cards and granting timed permission"
                    .into(),
            );
        }
    }

    pub(super) fn play_now(
        &self,
        from: &card_model::PlaySource,
        spells: &[card_model::Selector],
        count: &Option<u32>,
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        spells.iter().for_each(|s| selector(s, p));
        match from {
            // D-754. The granted trigger is verified in full above.
            card_model::PlaySource::EncodedCopy | card_model::PlaySource::ParadigmCopy => {}
            card_model::PlaySource::DelayedExiledCopy => {
                if !matches!(
                    e,
                    Effect::PlayNow {
                        cast_only: true,
                        free: true,
                        optional: true,
                        count: Some(1),
                        ..
                    }
                ) || !spells.is_empty()
                {
                    p("a combat trigger offers to cast a single copy for free".into());
                }
            }
            card_model::PlaySource::ExiledCopyThenLoss(amount) => {
                if *amount == 0
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            optional: true,
                            free: false,
                            count: Some(1),
                            ..
                        }
                    )
                    || !spells.is_empty()
                    || !matches!(
                        mode.targets.as_slice(),
                        [TargetFilter::CardInGraveyard { .. }]
                    )
                    || !matches!(
                        mode.groups.as_slice(),
                        [card_model::TargetGroup {
                            first: 0,
                            min: 0,
                            count: 1,
                            variable: None,
                            division: None,
                            pair: None,
                            ..
                        }]
                    )
                    || !matches!(&mode.effect, Effect::Seq(steps)
                            if matches!(steps.as_slice(), [Effect::Note(moved),play] if play == e &&
                                matches!(moved.as_ref(), Effect::Exile { what: ObjRef::Target(0) })))
                {
                    p("a paid copy with life loss needs one optional graveyard target".into());
                }
            }
            card_model::PlaySource::ExiledCopyForPrice { .. } => {
                if !matches!(
                    e,
                    Effect::PlayNow {
                        cast_only: true,
                        optional: true,
                        free: false,
                        count: Some(1),
                        ..
                    }
                ) || !spells.is_empty()
                    || !matches!(&mode.effect,Effect::Seq(steps) if matches!(steps.as_slice(),[Effect::Note(moved),play] if play==e &&
                            matches!(moved.as_ref(),Effect::Exile{what:ObjRef::Target(0)})))
                    || mode.targets
                        != [TargetFilter::EventPlayersGraveyard {
                            defender: true,
                            cards: card_model::Selector {
                                types: vec![CardType::Instant, CardType::Sorcery],
                                ..Default::default()
                            },
                        }]
                    || !matches!(
                        mode.groups.as_slice(),
                        [card_model::TargetGroup {
                            first: 0,
                            min: 0,
                            count: 1,
                            one_graveyard: false,
                            pair: None,
                            variable: None,
                            division: None
                        }]
                    )
                {
                    p("a fixed-price copy needs one optional instant or sorcery target from the defender's graveyard".into());
                }
            }
            card_model::PlaySource::ExiledCopy => {
                if !matches!(
                    e,
                    Effect::PlayNow {
                        cast_only: true,
                        optional: true,
                        count: Some(1),
                        ..
                    }
                ) || !spells.is_empty()
                    || !matches!(&mode.effect,Effect::Seq(steps) if matches!(steps.as_slice(),[..,Effect::Note(moved),play] if play==e &&
                            (matches!(moved.as_ref(),Effect::Exile{what:ObjRef::Target(0)})
                                && matches!(mode.targets.as_slice(),[TargetFilter::CardInGraveyard{..}]) ||
                            matches!(moved.as_ref(),Effect::ChooseCards{from:card_model::CardZone::Graveyard,to:card_model::CardDest::Exile,count:Amount::Fixed(1),..}))))
                {
                    p("a single copy requires the card just exiled".into());
                }
            }
            card_model::PlaySource::ExiledCopies
                if *mode == card_model::Mode::copy_targeted_graveyard_spells() => {}
            card_model::PlaySource::ExiledCopies
            | card_model::PlaySource::RepeatedExiledCopy(_) => {
                if let card_model::PlaySource::RepeatedExiledCopy(n) = from
                    && (!(2..=10).contains(n)
                        || !mode.groups.is_empty()
                        || mode.targets.as_slice()
                            != [TargetFilter::CardInGraveyard {
                                cards: card_model::Selector {
                                    types: vec![CardType::Instant, CardType::Sorcery],
                                    ..Default::default()
                                },
                                whose: Who::Any,
                            }]
                        || !matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.first(),Some(Effect::Note(moved))
                                if matches!(moved.as_ref(),Effect::Exile{what:ObjRef::Target(0)}))))
                {
                    p("repeated copies need a single targeted instant or sorcery card from a graveyard".into());
                }
                if !matches!(
                    e,
                    Effect::PlayNow {
                        cast_only: true,
                        free: true,
                        optional: true,
                        count: None,
                        ..
                    }
                ) || !spells.is_empty()
                    || !matches!(&mode.effect,Effect::Seq(parts)
                            if matches!(parts.as_slice(),[Effect::Note(moved),play,Effect::ThisSpellTo{to:card_model::CardDest::Exile,shuffle:false}]
                                if play == e && matches!(moved.as_ref(),Effect::Exile{what:ObjRef::Target(0)}
                                    | Effect::MoveAll {from:card_model::CardZone::Graveyard,whose:PlayerRef::You,to:card_model::CardDest::Exile,..})))
                {
                    p("exile copies require the complete exile and cast sequence".into());
                }
            }
            card_model::PlaySource::LinkedChapterSpells => {
                if *spells != chapter_spell_cards()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            optional: true,
                            free: false,
                            count: Some(1),
                            ..
                        }
                    )
                {
                    p("a chapter offers one paid instant or sorcery cast".into());
                }
            }
            card_model::PlaySource::ImprintedCopies | card_model::PlaySource::LinkedSpellCards => {
                if !mode.targets.is_empty()
                    || !spells.is_empty()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: None,
                            ..
                        }
                    )
                {
                    p("linked spells or copies may be cast one by one for free".into());
                }
            }
            card_model::PlaySource::Hideaway => {
                if !matches!(
                    e,
                    Effect::PlayNow {
                        cast_only: false,
                        free: true,
                        optional: true,
                        count: None | Some(1),
                        ..
                    }
                ) || !spells.is_empty()
                {
                    p("hideaway plays the linked cards for free".into());
                }
            }
            card_model::PlaySource::GraveyardAnyMana => {
                if mode.targets != [TargetFilter::DamagedPlayersCard]
                    || !mode.groups.is_empty()
                    || !spells.is_empty()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            free: false,
                            cast_only: true,
                            optional: true,
                            count: Some(1),
                            ..
                        }
                    )
                {
                    p("spending any mana requires one optional paid cast".into());
                }
            }
            card_model::PlaySource::HandOrGraveyardSpells { .. } => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !spells.is_empty()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: Some(2..=10),
                            ..
                        }
                    )
                    || !matches!(&mode.effect,Effect::Seq(parts)
                            if matches!(parts.as_slice(),[play,Effect::ThisSpellTo{to:card_model::CardDest::Exile,shuffle:false}] if play==e))
                {
                    p("a shared cast limit requires untargeted optional free casts and self-exile".into());
                }
            }
            card_model::PlaySource::TargetGraveyardSpell { .. } => {
                if mode.targets.as_slice() != [TargetFilter::Opponent]
                    || !mode.groups.is_empty()
                    || spells
                        != [card_model::Selector {
                            types: vec![CardType::Instant, CardType::Sorcery],
                            ..Default::default()
                        }]
                {
                    p("targeted mill needs the targeted opponent's full instant or sorcery filter".into());
                }
            }
            card_model::PlaySource::GraveyardSpell { .. } => {
                if mode.paid_graveyard_cast().is_some() {
                    return;
                }
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(spells, [s] if s.types==[CardType::Instant,CardType::Sorcery]
                            && s.mana_value_max.is_some())
                {
                    p("expected a bounded instant or sorcery cast from your graveyard without targets".into());
                }
            }
            card_model::PlaySource::GraveyardPair { exile } => {
                if *mode != card_model::Mode::graveyard_pair(*exile) {
                    p("a graveyard pair needs one optional instant and one optional sorcery target".into());
                }
            }
            card_model::PlaySource::GraveyardTargets { .. } => {
                let fits = match (mode.targets.as_slice(), mode.groups.as_slice(), count) {
                    (targets, groups, Some(1))
                        if card_model::TargetGroup::any_graveyard_spell(targets, groups)
                            || (groups.is_empty()
                                && targets == [TargetFilter::paid_graveyard_spell()]) =>
                    {
                        matches!(
                            e,
                            Effect::PlayNow {
                                free: true,
                                cast_only: true,
                                optional: true,
                                ..
                            }
                        )
                    }
                    (targets, groups, Some(1))
                        if card_model::TargetGroup::optional_graveyard_spell(targets, groups) =>
                    {
                        matches!(
                            e,
                            Effect::PlayNow {
                                free: false,
                                cast_only: true,
                                optional: true,
                                ..
                            }
                        )
                    }
                    (
                        [
                            TargetFilter::CardInGraveyard {
                                whose: card_model::Who::You,
                                ..
                            },
                        ],
                        [],
                        Some(1),
                    ) => true,
                    (
                        [
                            TargetFilter::CardInGraveyard {
                                whose: card_model::Who::Opponent,
                                ..
                            },
                        ],
                        [],
                        Some(1),
                    ) => matches!(e, Effect::PlayNow { free: true, .. }),
                    (
                        [
                            TargetFilter::EventPlayersGraveyard {
                                defender: false, ..
                            },
                        ],
                        [],
                        Some(1),
                    ) => matches!(
                        e,
                        Effect::PlayNow {
                            free: true,
                            cast_only: true,
                            optional: true,
                            ..
                        }
                    ),
                    (
                        [
                            TargetFilter::CardInGraveyard {
                                whose: card_model::Who::Opponent,
                                ..
                            },
                        ],
                        [group],
                        None,
                    ) => {
                        group.variable
                            == Some(card_model::VariableTargets::PerOpponent { required: false })
                    }
                    _ => false,
                };
                if !fits || !spells.is_empty() {
                    p("unexpected targets or spell restrictions for graveyard casting".into());
                }
            }
            card_model::PlaySource::MarkedExile(_) => {
                if !mode.targets.is_empty()
                    || !spells.is_empty()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: Some(1),
                            ..
                        }
                    )
                {
                    p("marked exile requires one optional untargeted free cast".into());
                }
            }
            card_model::PlaySource::ExiledOwnerLoss => {
                if !mode.targets.is_empty()
                    || !spells.is_empty()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: None,
                            ..
                        }
                    )
                    || !matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.as_slice(),
                            [Effect::Note(first),cast] if cast==e && random_graveyard_exile(first,PlayerRef::EachOpponent)))
                {
                    p("spell owner life loss requires one random exile from each opposing graveyard".into());
                }
            }
            card_model::PlaySource::LookAtHand(who) => {
                self.player(who, p);
                if *who != PlayerRef::TriggeringPlayer
                    || !mode.targets.is_empty()
                    || !spells.is_empty()
                    // D-2484. The look itself can be optional. In
                    // both cases, the cast remains a separate choice.
                    || (&mode.effect != e
                        && !matches!(&mode.effect, Effect::May(look) if look.as_ref() == e))
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: Some(1),
                            ..
                        }
                    )
                {
                    p("looking at a damaged player's hand allows one optional free spell".into());
                }
            }
            card_model::PlaySource::ExiledSpellOrPutLand => {
                if !mode.targets.is_empty()
                    || !spells.is_empty()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: Some(1),
                            ..
                        }
                    )
                    || !matches!(&mode.effect,Effect::Seq(parts)
                            if matches!(parts.as_slice(),[Effect::Note(first),cast] if cast==e && matches!(first.as_ref(),
                                Effect::ChooseCards{from:card_model::CardZone::Hand,to:card_model::CardDest::Exile,count:Amount::Fixed(1),must:true,..})))
                {
                    p(
                        "a land entry or free cast requires one card just exiled from a hand"
                            .into(),
                    );
                }
            }
            card_model::PlaySource::HandOrGraveyardLife { .. } => {
                if !matches!(
                    e,
                    Effect::PlayNow {
                        cast_only: true,
                        free: false,
                        optional: true,
                        count: Some(1),
                        ..
                    }
                ) || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(spells, [s] if matches!(s.types.as_slice(), [ty] if CardType::SPELL_TYPES.contains(ty))
                            && *s==card_model::Selector{ types:s.types.clone(), ..Default::default() })
                {
                    p("a hand or graveyard life price requires one optional spell of the specified type".into());
                }
            }
            card_model::PlaySource::OwnedSpellZones => {
                if !matches!(
                    e,
                    Effect::PlayNow {
                        cast_only: true,
                        free: true,
                        optional: true,
                        count: Some(1),
                        ..
                    }
                ) || !mode.targets.is_empty()
                    || spells
                        != [card_model::Selector {
                            supertypes: vec![card_model::Supertype::Legendary],
                            ..Default::default()
                        }]
                {
                    p(
                        "owned spells require one optional free legendary spell without targets"
                            .into(),
                    );
                }
            }
            card_model::PlaySource::HandSharedTypeOrToken { token } => {
                if token.is_empty()
                    || !spells.is_empty()
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || e != &mode.effect
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: Some(1),
                            ..
                        }
                    )
                {
                    p(
                        "a shared type and token fallback require one optional free cast from hand"
                            .into(),
                    );
                }
            }
            card_model::PlaySource::HandPermanentOrLand => {
                if !matches!(
                    e,
                    Effect::PlayNow {
                        cast_only: true,
                        free: true,
                        optional: true,
                        count: Some(1),
                        ..
                    }
                ) || !spells.is_empty()
                    || !mode.targets.is_empty()
                {
                    p("a permanent or land from hand offers one optional free cast without targets".into());
                }
            }
            card_model::PlaySource::OpponentsExile => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !spells.is_empty()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: Some(1..),
                            ..
                        }
                    )
                {
                    p("opponents' exiled cards require a bounded optional free cast".into());
                }
            }
            card_model::PlaySource::RandomLinkedSpell => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !spells.is_empty()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: Some(1),
                            ..
                        }
                    )
                {
                    p(
                        "the random linked card permits one optional spell without its mana cost"
                            .into(),
                    );
                }
            }
            card_model::PlaySource::ExiledOrToken { token } => {
                if token.is_empty()
                    || !spells.is_empty()
                    || !mode.targets.is_empty()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: false,
                            optional: true,
                            count: Some(1),
                            ..
                        }
                    )
                    || !matches!(&mode.effect, Effect::Seq(parts)
                            if matches!(parts.as_slice(), [Effect::Note(first),cast]
                                if cast==e && matches!(first.as_ref(),Effect::ExileTop{
                                    who:PlayerRef::TriggeringPlayer,count:Amount::Fixed(1)})))
                {
                    p("a token fallback needs one paid offer for the exiled top card".into());
                }
            }
            card_model::PlaySource::ExiledOrDamage(n) => {
                if *n == 0
                    || !spells.is_empty()
                    || !mode.targets.is_empty()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: false,
                            optional: true,
                            count: Some(1),
                            ..
                        }
                    )
                    || !matches!(&mode.effect, Effect::Seq(parts)
                        if matches!(parts.as_slice(), [Effect::Note(first),cast]
                            if cast==e && matches!(first.as_ref(),Effect::ExileTop{who:PlayerRef::You,count:Amount::Fixed(1)})))
                {
                    p("expected an optional paid cast after exiling your top card".into());
                }
            }
            card_model::PlaySource::Discarded => {
                if !spells.is_empty()
                    || !matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: Some(1),
                            ..
                        }
                    )
                    || !matches!(&mode.effect, Effect::Seq(parts)
                        if matches!(parts.as_slice(), [.., Effect::Note(discard), Effect::If{then,..}]
                            if then.as_ref() == e && matches!(discard.as_ref(), Effect::Discard{
                                who:PlayerRef::You, amount:Amount::Fixed(1), ..})))
                {
                    p("expected a conditional free cast after one discard".into());
                }
            }
            card_model::PlaySource::Objects(r) => self.obj(r, p),
            card_model::PlaySource::Zone { zone, cards } => {
                cards.iter().for_each(|s| selector(s, p));
                if *zone == card_model::CardZone::Command
                    && (!matches!(
                        e,
                        Effect::PlayNow {
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: Some(1),
                            ..
                        }
                    ) || !spells.is_empty()
                        || cards.as_slice()
                            != [card_model::Selector {
                                commander: Some(true),
                                ..Default::default()
                            }])
                {
                    p("a command zone offer must cast one owned commander".into());
                }
            }
        }
        if *count == Some(0) {
            p("cast none of them".into());
        }
    }

    pub(super) fn exile_for_cast(
        &self,
        rule: &card_model::ExileForCast,
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        use card_model::ExileForCast;
        let valid = if *rule == ExileForCast::ShuffleEachThenNonland {
            mode.effect == *e
                && mode.variable_targets() == Some(card_model::VariableTargets::EachPlayer)
        } else {
            mode.groups.is_empty()
                && match rule {
                    ExileForCast::TargetOpponent => {
                        mode.targets == [TargetFilter::Opponent] && mode.effect == *e
                    }
                    ExileForCast::OpponentNonland => {
                        mode.targets == [TargetFilter::Opponent]
                            && matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.as_slice(),
                                [first,Effect::Lasting{about:Some(ObjRef::Noted),until_end_of_turn:true,..}] if first==e))
                    }
                    ExileForCast::EachOpponent(1..) => {
                        mode.targets.is_empty()
                            && matches!(&mode.effect,Effect::RollDice(roll) if
                                roll.count==1 && roll.modifier==Amount::Fixed(0) && roll.then.is_none()
                                && roll.otherwise.is_none() && roll.rows.iter().all(|r|
                                    r.low>=1 && r.high<=u32::from(roll.sides) && !r.may_roll_again &&
                                    matches!(r.effect,Effect::ExileForCast(ExileForCast::EachOpponent(1..))))
                                && roll.rows.iter().map(|r|u64::from(r.high.saturating_sub(r.low))+1).sum::<u64>()==u64::from(roll.sides))
                    }
                    ExileForCast::EachOpponent(0) | ExileForCast::SuspendNonland(0) => false,
                    _ => mode.targets.is_empty() && mode.effect == *e,
                }
        };
        if !valid {
            p("exiling to cast needs its own library and one casting permission".into());
        }
    }
}
