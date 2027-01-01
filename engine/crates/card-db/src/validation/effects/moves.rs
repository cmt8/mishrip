//! Zone changes, departures, sacrifices, and linked returns.

use super::{
    Amount, CardType, Effect, EffectCheck, ObjRef, PlayerRef, TargetFilter, Who, entry_parts,
    player_graveyard_shuffle, selector,
};

pub(super) struct MoveAll<'a> {
    pub(super) from: &'a card_model::CardZone,
    pub(super) whose: &'a card_model::PlayerRef,
    pub(super) cards: &'a [card_model::Selector],
    pub(super) to: &'a card_model::CardDest,
    pub(super) random_bottom: &'a bool,
    pub(super) shuffle: &'a bool,
    pub(super) controller: &'a Option<card_model::PlayerRef>,
    pub(super) stat: &'a Option<Box<card_model::StatComparison>>,
}

impl EffectCheck<'_> {
    pub(super) fn shuffle_target_players_cards(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if !player_graveyard_shuffle(&mode.effect)
            || mode.targets.first() != Some(&TargetFilter::Player)
            || !mode
                .targets
                .iter()
                .skip(1)
                .all(|t| *t == TargetFilter::TargetPlayersGraveyard)
            || !matches!(mode.groups.as_slice(),
                    [card_model::TargetGroup { first: 1, count, min: 0, pair: None, variable: None, one_graveyard: false, division: None }]
                    if *count > 0 && mode.targets.len() == 1 + usize::from(*count))
        {
            p("shuffle requires a player and optional cards in that player's graveyard".into());
        }
    }

    pub(super) fn return_destroyed_targets(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        let group = matches!(&mode.effect,Effect::Seq(v)
               if matches!(v.as_slice(),[Effect::Note(first),Effect::ReturnDestroyedTargets]
                    if matches!(first.as_ref(),Effect::Together(batch)
                        if batch.len()==3 && batch.iter().enumerate().all(|(i,op)|matches!(op,Effect::Destroy{what:ObjRef::Target(n)} if i==usize::from(*n))))));
        let expected = TargetFilter::Permanent(vec![
            card_model::Selector {
                types: vec![CardType::Creature],
                ..Default::default()
            },
            card_model::Selector {
                types: vec![CardType::Planeswalker],
                other: true,
                ..Default::default()
            },
        ]);
        if !group
            || !matches!(mode.groups.as_slice(),[g] if g.first==0&&g.count==3&&g.min==0&&g.pair.is_none()&&g.variable.is_none()&&g.division.is_none()&&!g.one_graveyard)
            || mode.targets != vec![expected; 3]
        {
            p("returning destroyed cards requires one group of up to three creatures or other planeswalkers".into());
        }
    }

    pub(super) fn return_destroyed_creatures(
        &self,
        choose_one: &bool,
        entering: &[card_model::ContinuousEffect],
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        use card_model::ContinuousEffect as C;
        let chain = matches!(&mode.effect, Effect::Seq(sequence) if match sequence.as_slice() {
            [Effect::Note(first),Effect::LoseLife{who:PlayerRef::You,amount:Amount::X},
             Effect::If{test:card_model::Condition::Compare{
                 amount:Amount::X,cmp:card_model::Cmp::AtLeast,n:1..
             },then}]
                => *choose_one && entering.is_empty() && then.as_ref()==e
                    && matches!(first.as_ref(),Effect::DestroyCreaturesByStat(_))
                    && mode.targets.is_empty() && mode.groups.is_empty(),
            [Effect::Note(first),second,Effect::ThisSpellTo{to:card_model::CardDest::Exile,shuffle:false}]
                => *choose_one && second==e && matches!(first.as_ref(),Effect::DestroyAll(_)),
            [Effect::Note(first),Effect::Note(second),Effect::DelayedTrigger{objects:Some(ObjRef::Noted),..}]
                => !*choose_one && entering.is_empty() && second.as_ref()==e &&
                    matches!(first.as_ref(),Effect::Destroy{what:ObjRef::Target(0)}),
            _=>false,
        });
        if !chain
            || !entering.iter().all(|part| match part {
                C::AddTypes {
                    card_types,
                    land_types,
                    subtypes,
                } => {
                    card_types.is_empty()
                        && land_types.is_empty()
                        && !subtypes.is_empty()
                        && subtypes.iter().all(|s| card_model::is_creature_type(s))
                }
                C::AddColors(_) => true,
                _ => false,
            })
        {
            p("a controlled graveyard return must follow its own destruction and only add colors or creature types".into());
        }
    }

    pub(super) fn put_milled_permanent(
        &self,
        cards: &[card_model::Selector],
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        if matches!(e, Effect::PutMilledPermanents { up_to: 0 | 1, .. }) {
            p(
                "an optional group of milled permanents needs an upper bound of at least two"
                    .into(),
            );
        }
        let after_mill = matches!(&mode.effect, Effect::Seq(v)
        if matches!(v.as_slice(),[first,last] if last==e && {
            let first=match first {
                Effect::May(inner) if matches!(e,Effect::PutAnyMilledTapped(_)) => inner.as_ref(),
                _ => first,
            };
            matches!(first,Effect::Note(mill) if matches!(mill.as_ref(),Effect::Mill{who:PlayerRef::You,..})
                || matches!(e,Effect::PutMilledPermanent(_)) && matches!(mill.as_ref(),Effect::Mill{who:PlayerRef::Each,..}))
        }));
        if !after_mill
            || cards.is_empty()
            || cards.iter().any(|s| {
                s.types.is_empty()
                    || s.types.iter().any(|kind| {
                        matches!(
                            kind,
                            CardType::Instant | CardType::Sorcery | CardType::Kindred
                        )
                    })
                    || !matches!(s.mana_test, None | Some(card_model::ManaTest::EvenValue))
                    || *s
                        != card_model::Selector {
                            types: s.types.clone(),
                            mana_test: s.mana_test,
                            ..Default::default()
                        }
            })
        {
            p("expected a permanent type from the preceding mill".into());
        }
    }

    pub(super) fn recover_all_milled(
        &self,
        cards: &[card_model::Selector],
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        let person = match mode.targets.as_slice() {
            [] => Some(PlayerRef::You),
            [TargetFilter::Player | TargetFilter::Opponent] => Some(PlayerRef::Target(0)),
            _ => None,
        };
        if !mode.groups.is_empty()
            || !matches!(&mode.effect, Effect::Seq(steps) if matches!(steps.as_slice(),
                [Effect::Note(first), take] if take == e && matches!(**first, Effect::Mill{
                    who,amount:Amount::Fixed(1..)} if Some(who)==person)))
        {
            p("recovering all milled cards requires a preceding mill by one player".into());
        }
        cards.iter().for_each(|s| selector(s, p));
    }

    pub(super) fn recover_any_milled(
        &self,
        cards: &[card_model::Selector],
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        if !mode.targets.is_empty()
            || !mode.groups.is_empty()
            || !matches!(&mode.effect, Effect::Seq(steps) if matches!(steps.as_slice(),
                    [Effect::Note(mill),Effect::Note(pick),Effect::If{..}]
                        if matches!(**mill,Effect::Mill{who:PlayerRef::You,..}) && **pick == *e))
        {
            p("recovering any number requires your preceding mill and a follow-up test".into());
        }
        cards.iter().for_each(|s| selector(s, p));
    }

    pub(super) fn exile_until_target_leaves(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if !matches!(mode.effect, Effect::ExileUntilTargetLeaves)
            || !mode.groups.is_empty()
            || !matches!(mode.targets.as_slice(),
                    [TargetFilter::Permanent(a), TargetFilter::Permanent(b)]
                    if !a.is_empty() && !b.is_empty() && a.iter().all(|s|s.controller==Who::Opponent)
                    && b.iter().all(|s|s.controller==Who::You))
        {
            p("temporary exile needs an opposing permanent and a permanent you control".into());
        }
    }

    pub(super) fn exile_until_opponent_monarch(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        let creature = card_model::Selector {
            types: vec![CardType::Creature],
            controller: Who::Opponent,
            ..Default::default()
        };
        if !matches!(mode.effect, Effect::ExileUntilOpponentMonarch)
            || !mode.groups.is_empty()
            || mode.targets != [TargetFilter::Permanent(vec![creature])]
        {
            p("exile until an opponent becomes monarch needs one opposing creature".into());
        }
    }

    pub(super) fn exile_creature_and_graveyard(
        &self,
        who: &card_model::PlayerRef,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        self.player(who, p);
        if *who != PlayerRef::Target(0)
            || mode.targets != [TargetFilter::Opponent]
            || !mode.groups.is_empty()
        {
            p("choosing a creature and exiling the graveyard requires one target opponent".into());
        }
    }

    pub(super) fn put_one_exiled_land(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        let valid = matches!(&mode.effect,Effect::Seq(items)
                if matches!(items.as_slice(),[
                    Effect::Note(first),Effect::PutOneExiledLand,
                    Effect::Lasting{about:Some(ObjRef::Noted),until_end_of_turn:true,
                    while_source:false,until_your_next_turn:false,until_your_turn_begins:false,
                    until_your_next_end_step:false,..}
                ] if matches!(first.as_ref(),Effect::ExileTop{who:PlayerRef::You,count:Amount::Fixed(1..)})));
        if !valid || !mode.targets.is_empty() || !mode.groups.is_empty() {
            p("expected an optional land between top-card exile and casting permission".into());
        }
    }

    pub(super) fn put_exiled_permanents(
        &self,
        kind: &card_model::CardType,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        let from_top = matches!(&mode.effect, Effect::Seq(items)
                if matches!(items.as_slice(),[Effect::Note(first),Effect::PutExiledPermanents(_)]
                    if matches!(first.as_ref(), Effect::ExileTop{who:PlayerRef::You,count:Amount::Fixed(1..)})));
        if !from_top
            || !matches!(
                kind,
                CardType::Artifact
                    | CardType::Creature
                    | CardType::Enchantment
                    | CardType::Land
                    | CardType::Planeswalker
            )
        {
            p("expected a permanent type and a preceding exile from your library".into());
        }
    }

    pub(super) fn put_exiled_lands(
        &self,
        owner: &card_model::PlayerRef,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        self.player(owner, p);
        let follow_up = matches!(&mode.effect, Effect::Seq(v) if matches!(v.as_slice(), [
            Effect::ExileTop { who: PlayerRef::Target(0), count: Amount::Fixed(1..) },
            Effect::PutExiledLands { .. },
        ]));
        if *owner != PlayerRef::Target(0) || mode.targets != [TargetFilter::Opponent] || !follow_up
        {
            p(
                "choosing exiled lands requires the same targeted opponent who exiled top cards"
                    .into(),
            );
        }
    }

    pub(super) fn exile_same_name(
        &self,
        other_type: &Option<card_model::CardType>,
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        let expected = card_model::Selector {
            not_types: vec![CardType::Land],
            controller: Who::Opponent,
            ..Default::default()
        };
        if other_type.is_some()
            || !mode.groups.is_empty()
            || &mode.effect != e
            || !matches!(mode.targets.as_slice(), [TargetFilter::Permanent(filters)] if filters.as_slice() == [expected])
        {
            p("same-name token exile requires one opposing nonland permanent target".into());
        }
    }

    pub(super) fn remove_with_same_name(
        &self,
        other_type: &Option<card_model::CardType>,
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        let valid = match mode.targets.as_slice() {
            [TargetFilter::Creature] => *other_type == Some(CardType::Creature),
            [TargetFilter::Permanent(filters)] => {
                let mut expected = card_model::Selector::default();
                match other_type {
                    Some(ty) => expected.types.push(*ty),
                    None => expected.not_types.push(CardType::Land),
                }
                filters.as_slice() == [expected]
            }
            _ => false,
        };
        if !valid
            || !mode.groups.is_empty()
            || &mode.effect != e
            || !matches!(
                other_type,
                None | Some(
                    CardType::Creature
                        | CardType::Land
                        | CardType::Artifact
                        | CardType::Enchantment
                )
            )
        {
            p("same-name removal requires one matching permanent target".into());
        }
    }

    pub(super) fn sacrifice_to_tap(
        &self,
        what: &card_model::CardType,
        gain: &u32,
        draw: &u32,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        if !mode.targets.is_empty()
            || *gain == 0
            || *draw == 0
            || !card_model::KeepByType::PERMANENT_TYPES.contains(what)
        {
            p(
                "optional sacrifices require a permanent type and positive life gain and draws"
                    .into(),
            );
        }
    }

    pub(super) fn matching_sacrifices(
        &self,
        types: &[card_model::CardType],
        life_loss: &u32,
        draw: &u32,
        p: &mut dyn FnMut(String),
    ) {
        if types.is_empty()
            || *life_loss == 0
            || *draw == 0
            || types.iter().any(|t| {
                matches!(
                    t,
                    card_model::CardType::Instant | card_model::CardType::Sorcery
                )
            })
        {
            p("matching sacrifices require permanent types, life loss and draws".into());
        }
    }

    pub(super) fn sacrifice_choice(
        &self,
        who: &card_model::PlayerRef,
        cards: &[card_model::Selector],
        a: &Option<card_model::Amount>,
        up_to: &bool,
        greatest_mana_value: &bool,
        p: &mut dyn FnMut(String),
    ) {
        if *greatest_mana_value && (*up_to || *a != Some(Amount::Fixed(1)) || cards.is_empty()) {
            p("greatest mana value requires a mandatory choice of one matching permanent".into());
        }
        self.player(who, p);
        cards.iter().for_each(|s| selector(s, p));
        if let Some(a) = a {
            self.amount(a, p);
        } else if !up_to {
            p("an unbounded sacrifice choice must be optional".into());
        }
    }

    pub(super) fn controller_sacrifices(
        &self,
        what: &card_model::ObjRef,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        let targeted = matches!(what, ObjRef::Target(0))
            && matches!(
                mode.targets.as_slice(),
                [TargetFilter::Permanent(_)
                    | TargetFilter::Creature
                    | TargetFilter::DamagedPlayersCreature]
            );
        if !targeted && !matches!(what, ObjRef::Host | ObjRef::This | ObjRef::Noted) {
            p("the controller must have a battlefield permanent to sacrifice".into());
        }
    }

    pub(super) fn manifest(
        &self,
        who: &card_model::PlayerRef,
        how: &card_model::ManifestMode,
        a: &card_model::Amount,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        match how {
            card_model::ManifestMode::Hand { cloak: false }
                if *who == PlayerRef::TargetedPlayers =>
            {
                if !matches!(a, Amount::Fixed(1..))
                    || !matches!(mode.groups.as_slice(),
                            [card_model::TargetGroup{first:0,count,min:0,variable:None,..}]
                            if usize::from(*count)==mode.targets.len())
                    || !mode.targets.iter().all(|t| *t == TargetFilter::Player)
                {
                    p(
                        "manifesting from targeted hands requires one optional group of players"
                            .into(),
                    );
                }
            }
            card_model::ManifestMode::TriggeringPlayerLibrary
                if *who != PlayerRef::You || *a != Amount::Fixed(1) =>
            {
                p(
                    "manifest from the event player's library takes one card under your control"
                        .into(),
                )
            }
            card_model::ManifestMode::Hand { .. } if *a != Amount::Fixed(1) => {
                p("manifest from hand takes one card".into())
            }
            card_model::ManifestMode::Dread if !matches!(a, Amount::Fixed(1 | 2)) => {
                p("manifest dread once or twice".into())
            }
            _ => {}
        }
        self.player(who, p);
        self.amount(a, p);
    }

    pub(super) fn put_into(
        &self,
        what: &card_model::ObjRef,
        to: &card_model::CardDest,
        controller: &Option<card_model::PlayerRef>,
        entering: &[card_model::ContinuousEffect],
        p: &mut dyn FnMut(String),
    ) {
        self.destination(to, p);
        if !entering.is_empty() {
            if !matches!(to, card_model::CardDest::Battlefield { .. }) {
                p("entry effect off the battlefield".into());
            }
            entry_parts(entering, p);
        }
        if let Some(c) = controller {
            if !matches!(to, card_model::CardDest::Battlefield { .. })
                && !self.mode.returns_attacking_damaged_player()
            {
                p("under whose control, off the battlefield".into());
            }
            if c.may_refer_to_many() {
                p("under the control of one player".into());
            }
            self.player(c, p);
        }
        if !(matches!(
            to,
            card_model::CardDest::LibraryTop | card_model::CardDest::LibraryBottom
        ) && self.moves_spell(what))
        {
            self.obj(what, p)
        }
    }

    pub(super) fn move_all(&self, args: MoveAll<'_>, p: &mut dyn FnMut(String)) {
        let MoveAll {
            from,
            whose,
            cards,
            to,
            random_bottom,
            shuffle,
            controller,
            stat,
        } = args;

        if let Some(test) = stat {
            if *from != card_model::CardZone::Battlefield
                || !matches!(cards, [s] if s.types.as_slice() == [card_model::CardType::Creature] && s.one_of.is_empty())
                || !matches!(
                    test.count,
                    Amount::Count(_) | Amount::CardsIn { .. } | Amount::HandSize
                )
            {
                p("a stat comparison needs a battlefield creature filter and a count".into());
            }
            self.amount(&test.count, p);
        }
        if *random_bottom
            && (*from != card_model::CardZone::Graveyard
                || *to != card_model::CardDest::LibraryBottom
                || *shuffle
                || controller.is_some()
                || !matches!(whose, PlayerRef::Target(_))
                || !cards.is_empty())
        {
            p("random bottom requires one target player's graveyard and no shuffle".into());
        }
        self.destination(to, p);
        self.player(whose, p);
        cards.iter().for_each(|s| selector(s, p));
    }

    pub(super) fn exile_with_suspend(
        &self,
        what: &card_model::ObjRef,
        time: &u32,
        counter: &bool,
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        let copied = *what == ObjRef::Triggering
            && !counter
            && mode.targets.is_empty()
            && matches!(&mode.effect,Effect::Seq(steps) if matches!(steps.as_slice(),
                    [Effect::CopySpell{what:ObjRef::Triggering,..},Effect::ExileWithSuspend{..}]));
        let payment = *what == ObjRef::Noted
            && !counter
            && mode.targets.is_empty()
            && mode.groups.is_empty()
            && mode.effect == *e;
        if *time == 0
            || !copied
                && !payment
                && (!matches!(what, ObjRef::Target(0))
                    || !mode.groups.is_empty()
                    || !matches!(
                        (counter, mode.targets.as_slice()),
                        (true, [TargetFilter::Spell | TargetFilter::SpellMatching(_)])
                            | (false, [TargetFilter::Creature | TargetFilter::Permanent(_)])
                    ))
        {
            p("exile with suspend needs one spell to counter or one permanent and positive time counters".into());
        }
    }

    pub(super) fn this_spell_to(&self, to: &card_model::CardDest, p: &mut dyn FnMut(String)) {
        self.destination(to, p);
        if matches!(
            to,
            card_model::CardDest::Battlefield { .. } | card_model::CardDest::Graveyard
        ) {
            p("a resolving spell goes to exile, a hand or a library, if not the graveyard".into());
        }
    }

    pub(super) fn search_for_exiled_creatures(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        use card_model::Selector;
        // D-649. Count a batch of real exiles, never an unrelated
        // selection, an unbound target or the cards of an older step.
        let creature = Selector {
            types: vec![CardType::Creature],
            controller: Who::Opponent,
            ..Selector::default()
        };
        let valid = matches!(&mode.effect, Effect::Seq(steps)
        if matches!(steps.as_slice(), [Effect::Note(first), Effect::SearchForExiledCreatures]
            if match first.as_ref(){
                Effect::Exile { what: ObjRef::Target(0) } => mode.targets == [TargetFilter::Permanent(vec![creature.clone()])],
                Effect::MoveAll { from: card_model::CardZone::Battlefield, whose:PlayerRef::Each, cards, to:card_model::CardDest::Exile,shuffle:false,random_bottom:false,controller:None,stat:None } => mode.targets.is_empty() && cards.as_slice() == [creature],
                _=>false
            }));
        if !valid {
            p("a compensating land search needs a linked creature exile".into());
        }
    }

    pub(super) fn reveal_creature_per_exile(&self, p: &mut dyn FnMut(String)) {
        use card_model::TargetGroup;
        let mode = self.mode;
        let valid = mode.targets == [TargetFilter::Creature, TargetFilter::Creature]
            && mode.groups
                == [TargetGroup {
                    first: 0,
                    count: 2,
                    min: 2,
                    variable: None,
                    pair: None,
                    division: None,
                    one_graveyard: false,
                }]
            && matches!(&mode.effect, Effect::Seq(steps)
                if matches!(steps.as_slice(), [Effect::Note(first), Effect::RevealCreaturePerExile]
                    if matches!(first.as_ref(), Effect::Together(batch) if matches!(batch.as_slice(),
                        [Effect::Exile {what:ObjRef::Target(0)},Effect::Exile {what:ObjRef::Target(1)}]))));
        if !valid {
            p(
                "a reveal per exiled creature requires a single group of two creature exiles"
                    .into(),
            );
        }
    }

    pub(super) fn cloak_for_exiled(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        let valid = mode.variable_targets() == Some(card_model::VariableTargets::PerPlayer)
            && mode.targets
                == [card_model::TargetFilter::Permanent(vec![
                    card_model::Selector {
                        not_types: vec![card_model::CardType::Land],
                        ..Default::default()
                    },
                ])]
            && matches!(&mode.effect, Effect::Seq(steps)
                    if matches!(steps.as_slice(), [Effect::Note(batch),Effect::CloakForExiled]
                        if matches!(batch.as_ref(),Effect::EachTarget(inner)
                            if matches!(inner.as_ref(),Effect::Exile {what:ObjRef::Target(0)}))));
        if !valid {
            p("cloak recipients require the preceding per-player exile".into());
        }
    }
}
