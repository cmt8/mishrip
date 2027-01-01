//! Library, search, reveal and pile instructions.

use super::{
    Amount, CardType, Effect, EffectCheck, ObjRef, PlayerRef, TargetFilter, Who,
    matching_land_search, selector,
};

pub(super) struct Dig<'a> {
    pub(super) note_revealed: &'a bool,
    pub(super) attach_equipment: &'a bool,
    pub(super) entry_counters: &'a Option<card_model::EntryCounterBonus>,
    pub(super) who: &'a card_model::PlayerRef,
    pub(super) count: &'a card_model::Amount,
    pub(super) cards: &'a [card_model::Selector],
    pub(super) to: &'a card_model::CardDest,
    pub(super) rest: &'a card_model::CardDest,
    pub(super) reveal: &'a bool,
    pub(super) reveal_taken: &'a bool,
    pub(super) take: &'a card_model::Take,
    pub(super) rest_random: &'a bool,
}

pub(super) struct ChooseCards<'a> {
    pub(super) who: &'a card_model::PlayerRef,
    pub(super) from: &'a card_model::CardZone,
    pub(super) cards: &'a [card_model::Selector],
    pub(super) count: &'a card_model::Amount,
    pub(super) to: &'a card_model::CardDest,
    pub(super) by: &'a card_model::Picker,
    pub(super) shown: &'a card_model::HandShown,
    pub(super) from_all: &'a bool,
    pub(super) gain_control: &'a bool,
    pub(super) search_also: &'a [card_model::CardZone],
    pub(super) must: &'a bool,
    pub(super) shuffle: &'a bool,
    pub(super) share_land_type: &'a bool,
    pub(super) selection: &'a Option<card_model::CardSelectionRule>,
    pub(super) optional: &'a bool,
    pub(super) reveal: &'a bool,
}

pub(super) struct PrivateDig<'a> {
    pub(super) library: &'a card_model::PlayerRef,
    pub(super) count: &'a card_model::Amount,
    pub(super) choose_one: &'a bool,
    pub(super) choose_multiple: &'a Option<u32>,
    pub(super) source_controller: &'a bool,
    pub(super) rest_to_graveyard: &'a bool,
    pub(super) ordered_bottom: &'a bool,
    pub(super) permission: &'a card_model::ExilePlay,
}

impl EffectCheck<'_> {
    pub(super) fn assign_found_land(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        let paired = matches!(&mode.effect, Effect::Seq(steps) if matches!(steps.as_slice(),
                [Effect::Note(search),Effect::AssignFoundLand,Effect::Shuffle{who:PlayerRef::You}]
                if matches!(search.as_ref(),Effect::ChooseCards {
                    from:card_model::CardZone::Library,who:PlayerRef::You,
                    by:card_model::Picker::Owner,to:card_model::CardDest::Stay,
                    must:false,reveal:true,optional:false,shuffle:false,cards,..}
                    if !cards.is_empty() && cards.iter().all(|s| s.types==[CardType::Land] ||
                        s.subtypes.as_slice()==["Gate"]))));
        if !paired || !mode.targets.is_empty() || !mode.groups.is_empty() {
            p("land distribution needs a preceding revealed land search and one shuffle".into());
        }
    }

    pub(super) fn private_piles(
        &self,
        count: &u32,
        separator: &card_model::PileSeparator,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        let targeted = *separator == card_model::PileSeparator::TargetOpponent;
        if *count == 0
            || !mode.groups.is_empty()
            || if targeted {
                mode.targets != [TargetFilter::Opponent]
            } else {
                !mode.targets.is_empty()
            }
        {
            p("a private split needs a positive count and its exact opponent choice".into());
        }
    }

    pub(super) fn search_graveyard_name(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        let target = TargetFilter::CardInGraveyard {
            whose: Who::Any,
            cards: card_model::Selector {
                not_supertypes: vec![card_model::Supertype::Basic],
                ..Default::default()
            },
        };
        if mode.targets != [target]
            || !mode.groups.is_empty()
            || !matches!(mode.effect, Effect::SearchGraveyardName)
        {
            p("a matching-name search requires one nonbasic graveyard target".into());
        }
    }

    pub(super) fn named_search(&self, n: &u32, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if *n == 0
            || mode.targets != [TargetFilter::Opponent]
            || !mode.groups.is_empty()
            || !matches!(
                mode.effect,
                Effect::SearchNamedCards(_) | Effect::SearchNamedAndDraw(_)
            )
        {
            p("a named search requires one opponent target and a positive limit".into());
        }
    }

    pub(super) fn opponents_exile_to_mana_value(&self, minimum: &u32, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        if *minimum == 0
            || !mode.targets.is_empty()
            || !mode.groups.is_empty()
            || !(matches!(&mode.effect,Effect::Note(first) if first.as_ref()==e)
                || matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.as_slice(),
                        [Effect::Note(first),Effect::Lasting {
                            abilities, about: Some(ObjRef::Noted),
                            until_end_of_turn: true, while_source: false,
                            until_your_next_turn: false, until_your_turn_begins: false,
                            until_your_next_end_step: false
                        }] if first.as_ref()==e && abilities.len()==1)))
        {
            p("opponents exiling to a total requires a positive minimum and at most one untargeted permission".into());
        }
    }

    pub(super) fn exile_to_mana_value(&self, minimum: &u32, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        if *minimum == 0
            || !mode.targets.is_empty()
            || !mode.groups.is_empty()
            || !matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.as_slice(),
                    [Effect::Note(first),Effect::PlayNow{
                      from:card_model::PlaySource::Objects(ObjRef::Noted),cast_only:true,free:true,
                      optional:true,count:None,spells}] if first.as_ref()==e && spells.is_empty()))
        {
            p("exiling to a mana value requires a positive minimum and an optional free cast sequence".into());
        }
    }

    pub(super) fn repeat_look(&self, count: &u32, life: &u32, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if *count < 2
            || *life == 0
            || !mode.targets.is_empty()
            || !matches!(mode.effect, Effect::RepeatLook { .. })
        {
            p("repeated look needs an untargeted group of cards and positive life payment".into());
        }
    }

    pub(super) fn exile_by_reveal(
        &self,
        comparison: &card_model::RevealComparison,
        p: &mut dyn FnMut(String),
    ) {
        let mode = self.mode;
        let good = match comparison {
            card_model::RevealComparison::TargetPowerAtMost => {
                mode.targets == [TargetFilter::Creature]
            }
            card_model::RevealComparison::CreatureOrPlaneswalkerManaValueLess => {
                mode.targets.is_empty()
            }
        };
        if !good || !mode.groups.is_empty() {
            p("invalid targets for an exile based on a revealed card".into());
        }
    }

    pub(super) fn exile_bottom(
        &self,
        who: &card_model::PlayerRef,
        permission: &Option<card_model::ExilePlay>,
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        let valid = match permission {
            None => *who == PlayerRef::Target(0) && mode.targets == [TargetFilter::Opponent],
            Some(rule) => {
                *who == PlayerRef::EachOpponent
                    && mode.targets.is_empty()
                    && rule.cast_only
                    && rule.permanent_only
                    && !rule.creature_only
                    && rule.requires_control.is_none()
            }
        };
        if &mode.effect != e || !mode.groups.is_empty() || !valid {
            p(
                "bottom exile requires one opponent or private permanent spells from each opponent"
                    .into(),
            );
        }
    }

    pub(super) fn private_dig(&self, args: PrivateDig<'_>, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        let PrivateDig {
            library,
            count,
            choose_one,
            choose_multiple,
            source_controller,
            rest_to_graveyard,
            ordered_bottom,
            permission,
        } = args;

        self.amount(count, p);
        let targeted = &mode.effect == e
            && !rest_to_graveyard
            && !source_controller
            && *library == PlayerRef::Target(0)
            && mode.targets == [TargetFilter::Opponent]
            && matches!(
                (choose_one, count),
                (_, Amount::Fixed(1..)) | (false, Amount::X)
            );
        if let Some(n) = choose_multiple
            && (!targeted
                || *choose_one
                || *n < 2
                || !matches!(count, Amount::Fixed(total) if n < total))
        {
            p("private group needs a positive proper subset of the targeted cards".into());
        }
        let combat = mode.targets.is_empty()
            && *library == PlayerRef::TriggeringPlayer
            && *choose_one
            && if *rest_to_graveyard {
                !source_controller && &mode.effect == e && matches!(count, Amount::Fixed(1..))
            } else {
                *count == Amount::Fixed(1)
            }
            && (&mode.effect == e
                || matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.as_slice(),[Effect::CreateToken{who:PlayerRef::You,..},tail] if tail==e)));
        let own = *library == PlayerRef::You
            && &mode.effect == e
            && mode.targets.is_empty()
            && mode.groups.is_empty()
            && *choose_one
            && !*source_controller
            && !*rest_to_graveyard
            && matches!(count, Amount::Fixed(1..))
            && permission.cast_only
            && permission.spend == card_model::ExileSpend::Normal;
        let active = *library == PlayerRef::Active
            && &mode.effect == e
            && mode.targets.is_empty()
            && mode.groups.is_empty()
            && *choose_one
            && *count == Amount::Fixed(1)
            && !*source_controller
            && !*rest_to_graveyard;
        let conditional = *library == PlayerRef::You
            && &mode.effect == e
            && mode.targets.is_empty()
            && mode.groups.is_empty()
            && matches!(count, Amount::Fixed(1..))
            && !*source_controller
            && !*choose_one
            && choose_multiple.is_none()
            && !*rest_to_graveyard
            && !permission.cast_only
            && permission.spend == card_model::ExileSpend::Normal
            && permission.requires_control.is_some();
        if !targeted && !combat && !own && !active && !conditional
            || permission.requires_control.is_some() != conditional
            || *ordered_bottom != own
            || permission.creature_only != own
            || permission.permanent_only
        {
            p("private exile requires a targeted library, the active player, combat damage or a creature spell grant from your library".into());
        }
    }

    /// D-2478. The second note changes the group from cards in
    /// exile to the entrant selected from among exactly those cards.
    fn temporary_exiled_entry(&self) -> bool {
        let Effect::Seq(parts) = &self.mode.effect else {
            return false;
        };
        self.mode.targets.is_empty()
            && self.mode.groups.is_empty()
            && matches!(parts.as_slice(),[
                Effect::DestroyAll(_), Effect::Note(exiled), Effect::Note(pick),
                Effect::Apply { what: ObjRef::Noted, effects, until_end_of_turn:false },
                Effect::DelayedTrigger { window:card_model::DelayWindow::Next, objects:Some(ObjRef::Noted),
                    player:None,amount:None,one:true,every_time:false,..}
            ] if matches!(exiled.as_ref(),Effect::ExileTop{who:PlayerRef::You,count:Amount::EnteredThisTurn{..}})
                && pick.as_ref()==self.e
                && matches!(effects.as_slice(),[card_model::ContinuousEffect::AddKeywords(ks)] if ks.as_slice()==[card_model::Keyword::Haste]))
    }

    pub(super) fn choose_cards(&self, args: ChooseCards<'_>, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        let ChooseCards {
            who,
            from,
            cards,
            count,
            to,
            by,
            shown,
            from_all,
            gain_control,
            search_also,
            must,
            shuffle,
            share_land_type,
            selection,
            optional,
            reveal,
        } = args;

        use card_model::{CardDest, CardZone, Picker};
        if *who == PlayerRef::TargetedPlayers {
            let pair = matches!(
                mode.groups.as_slice(),
                [card_model::TargetGroup {
                    first: 0,
                    count: 2,
                    min: 2,
                    variable: None,
                    ..
                }]
            ) && mode.targets == [TargetFilter::Player, TargetFilter::Player]
                && *to == CardDest::LibraryTop
                && *must
                && !*optional
                && cards.is_empty();
            let any = mode.variable_targets() == Some(card_model::VariableTargets::AnyNumber)
                && mode.targets == [TargetFilter::Player]
                && matches!(*to, CardDest::Battlefield { tapped: false })
                && !*must
                && *optional
                && *cards
                    == [card_model::Selector {
                        types: vec![CardType::Land],
                        supertypes: vec![card_model::Supertype::Basic],
                        ..Default::default()
                    }];
            if !(pair || any)
                || *from != CardZone::Library
                || *by != Picker::Owner
                || !*shuffle
                || *count != Amount::Fixed(1)
                || *from_all
                || *share_land_type
                || *gain_control
                || selection.is_some()
                || !search_also.is_empty()
                || !matches!(
                    e,
                    Effect::ChooseCards {
                        reveal: false,
                        shown: card_model::HandShown::No,
                        ..
                    }
                )
            {
                p("each targeted player must search only their own library".into());
            }
        }
        let hand_slots = *selection == Some(card_model::CardSelectionRule::OnePerFilter)
            && *from == CardZone::Hand
            && *to == (CardDest::Battlefield { tapped: false })
            && !*shuffle
            && !*optional
            && !*gain_control
            && !*reveal
            && shown.is_no()
            && cards.iter().all(|s| {
                matches!(s.types.as_slice(), [ty]
                    if card_model::KeepByType::PERMANENT_TYPES.contains(ty)
                        && s == &card_model::Selector { types: vec![*ty], ..Default::default() })
            });
        if *selection == Some(card_model::CardSelectionRule::OnePerFilter)
            && (*from != CardZone::Library && !hand_slots
                || !(2..=5).contains(&cards.len())
                || *count != Amount::Fixed(cards.len() as u32)
                || cards
                    .iter()
                    .any(|s| s == &card_model::Selector::default() || s.noted.is_some()))
        {
            p(
                "one card of each kind requires two to five qualified search or hand entry slots"
                    .into(),
            );
        }
        if *selection == Some(card_model::CardSelectionRule::SharesColorWithPermanent)
            && (*from != CardZone::Library
                || *to != CardDest::Hand
                || *count != Amount::Fixed(1)
                || !*shuffle
                || !matches!(e, Effect::ChooseCards { reveal: true, .. })
                || !matches!(cards,[s] if !s.types.is_empty()
                        && s.types.iter().all(|t|card_model::KeepByType::PERMANENT_TYPES.contains(t))
                        && s.noted.is_none()))
        {
            p("shared colors require one named class of permanents and a single revealed library choice".into());
        }
        if *selection == Some(card_model::CardSelectionRule::AttachEquipmentAfterEntry)
            && (*from != CardZone::Library
                || *count != Amount::Fixed(1)
                || *to != (CardDest::Battlefield { tapped: false })
                || !*shuffle
                || *optional
                || !matches!(cards,[s] if s.subtypes==["Equipment"]))
        {
            p("attachment after search requires a single Equipment from your library".into());
        }
        if *selection == Some(card_model::CardSelectionRule::DistinctAuraWithinEnteringManaValue)
            && (*from != CardZone::Library
                || *count != Amount::Fixed(1)
                || *to != (CardDest::Battlefield { tapped: false })
                || !*shuffle
                || *cards
                    != [card_model::Selector {
                        subtypes: vec!["Aura".into()],
                        ..Default::default()
                    }])
        {
            p("attached Aura search needs one Aura from your library".into());
        }
        if *selection == Some(card_model::CardSelectionRule::SharesNameWithChosen)
            && !matching_land_search(mode)
        {
            p("a name match requires a preceding choice of a controlled land".into());
        }
        if *selection == Some(card_model::CardSelectionRule::ExileUntilSourceLeaves) {
            if e == &Effect::temporary_hand_exile() || e == &Effect::opponents_exile_from_hand() {
                if !matches!(&mode.effect,Effect::Imprint(inner) if inner.as_ref()==e) {
                    p("temporary hand exile requires the linked entry trigger".into());
                }
            } else if *from != CardZone::Battlefield
                || *to != CardDest::Exile
                || *who != PlayerRef::You
                || *by != Picker::Owner
                || *from_all
                || *must
                || *shuffle
                || *share_land_type
                || !search_also.is_empty()
                || !matches!(cards, [s] if s.controller==Who::You && *count==Amount::Count(s.clone()))
            {
                p(
                    "temporary exile needs a matching any-number choice from your battlefield"
                        .into(),
                );
            }
        } else if *selection == Some(card_model::CardSelectionRule::AttachToSource) {
            if *from != CardZone::Hand
                || search_also != [CardZone::Graveyard]
                || *count != Amount::Fixed(1)
                || !matches!(to, CardDest::Battlefield { .. })
                || cards.iter().any(|s| !s.types.is_empty())
            {
                p("entry attached to the source needs one Aura or Equipment from hand or graveyard".into());
            }
        } else if matches!(
            selection,
            Some(card_model::CardSelectionRule::HandIfControl(_))
        ) {
            if *from != CardZone::Library
                || *to != CardDest::LibraryTop
                || *who != PlayerRef::You
                || *by != Picker::Owner
                || *count != Amount::Fixed(1)
                || *must
                || !*shuffle
                || *optional
                || *from_all
                || *gain_control
                || *share_land_type
                || !search_also.is_empty()
                || cards
                    != [card_model::Selector {
                        types: vec![card_model::CardType::Artifact],
                        ..Default::default()
                    }]
                || !matches!(
                    e,
                    Effect::ChooseCards {
                        reveal: true,
                        shown: card_model::HandShown::No,
                        ..
                    }
                )
            {
                p(
                    "the conditional destination needs one revealed artifact from your library"
                        .into(),
                );
            }
        } else if let Some(card_model::CardSelectionRule::LibraryBelow(n)) = selection {
            if *n == 0
                || *n == u32::MAX
                || *from != CardZone::Library
                || *to != CardDest::LibraryTop
                || *who != PlayerRef::You
                || *by != Picker::Owner
                || *count != Amount::Fixed(1)
                || !*must
                || !*shuffle
                || *optional
                || *from_all
                || *gain_control
                || *share_land_type
                || !search_also.is_empty()
                || !cards.is_empty()
                || !matches!(e, Effect::ChooseCards { reveal: false, .. })
            {
                p(
                    "placement at depth needs one mandatory unrevealed card from your library"
                        .into(),
                );
            }
        } else if matches!(
            selection,
            Some(
                card_model::CardSelectionRule::HandOrGraveyard
                    | card_model::CardSelectionRule::HandOrArtifact
            )
        ) {
            if *selection == Some(card_model::CardSelectionRule::HandOrArtifact)
                && (!cards.is_empty()
                    || !matches!(
                        e,
                        Effect::ChooseCards {
                            reveal: false,
                            shown: card_model::HandShown::No,
                            ..
                        }
                    ))
                || *from != CardZone::Library
                || *to != CardDest::Hand
                || *who != PlayerRef::You
                || *by != Picker::Owner
                || *count != Amount::Fixed(1)
                || !*shuffle
                || *optional
                || *from_all
                || *gain_control
                || *share_land_type
                || !search_also.is_empty()
                || *must != cards.is_empty()
                || !cards.is_empty() && !matches!(e, Effect::ChooseCards { reveal: true, .. })
            {
                p("a destination choice requires one card from your library and a reveal for a filtered search".into());
            }
        } else if let Some(card_model::CardSelectionRule::AttackIfType(kind)) = selection {
            if matches!(kind, CardType::Instant | CardType::Sorcery)
                || *e != Effect::conditional_hand_attacker(*kind)
                || &mode.effect != e
                || !mode.targets.is_empty()
                || !mode.groups.is_empty()
            {
                p(
                    "conditional attack requires a single optional creature placement from hand"
                        .into(),
                );
            }
        } else if *selection == Some(card_model::CardSelectionRule::GiveOneLand) {
            if !matches!(count, Amount::Fixed(n @ 1..) if *mode == card_model::Mode::share_basic_lands(*n))
            {
                p("sharing land requires each opponent's optional basic land search, tapped entries and final shuffle".into());
            }
        } else if *selection == Some(card_model::CardSelectionRule::RandomPlayer) {
            if *mode != card_model::Mode::random_graveyard_copy() {
                p("a random player's graveyard choice requires an immediate copy of the exiled card".into());
            }
        } else if selection.is_some()
            && (*who != PlayerRef::You
                || *by != Picker::Owner
                || !hand_slots && !matches!(from, CardZone::Library | CardZone::Graveyard)
                || *share_land_type
                || !search_also.is_empty()
                || *from_all
                || *must
                || cards.is_empty())
        {
            p("choosing related cards requires an optional number from your own library or graveyard".into());
        }
        if *from == CardZone::Hand && !search_also.is_empty() {
            // D-1049. A private choice, never a library search.
            if search_also != [CardZone::Graveyard]
                || *who != PlayerRef::You
                || *by != Picker::Owner
                || !matches!(
                    to,
                    CardDest::Battlefield { .. } | CardDest::BattlefieldWithCounters { .. }
                )
                || *must
                || *shuffle
                || *from_all
                || *gain_control
                || *share_land_type
                || *optional
                || !shown.is_no()
                || !matches!(e, Effect::ChooseCards { reveal: false, .. })
                || cards.is_empty()
                || cards.iter().any(|s| {
                    s.noted.is_some()
                        || !matches!(s.controller, card_model::Who::Any | card_model::Who::You)
                        || if s.types.is_empty() {
                            s.subtypes.is_empty()
                                || s.subtypes
                                    .iter()
                                    .any(|t| !matches!(t.as_str(), "Aura" | "Equipment"))
                        } else {
                            s.types
                                .iter()
                                .any(|t| !card_model::KeepByType::PERMANENT_TYPES.contains(t))
                        }
                })
            {
                p("combined hand and graveyard entry requires your own qualifying permanent cards".into());
            }
        } else if !search_also.is_empty()
            && (*from != CardZone::Library
                || !matches!(
                    search_also,
                    [CardZone::Graveyard]
                        | [CardZone::Hand]
                        | [CardZone::Graveyard, CardZone::Hand]
                )
                || *who != PlayerRef::You
                || *by != Picker::Owner
                || !matches!(to, CardDest::Hand | CardDest::Battlefield { .. })
                || *to == CardDest::Hand && search_also.contains(&CardZone::Hand)
                || *count != Amount::Fixed(1)
                || *must
                || !shuffle
                || *share_land_type
                || *optional
                || cards.is_empty()
                || cards.iter().any(|s| {
                    s.noted.is_some()
                        || !matches!(s.controller, card_model::Who::Any | card_model::Who::You)
                        || *s
                            == card_model::Selector {
                                controller: s.controller,
                                ..Default::default()
                            }
                }))
        {
            p("searching several zones requires one qualified card from your own zones".into());
        }
        if *from_all
            && (!matches!(from, CardZone::Battlefield | CardZone::Graveyard)
                || *who != PlayerRef::You
                || *by != Picker::Owner
                || matches!(
                    to,
                    CardDest::LibraryTop | CardDest::LibraryBottom | CardDest::Stay
                ))
        {
            p("combined choice requires a single public pool".into());
        }
        if *from == CardZone::Exile && !*gain_control && matches!(to, CardDest::Battlefield { .. })
        {
            let eligible = *who==PlayerRef::You && *by==Picker::Owner && !*must && !*optional && !*shuffle && !*reveal
                    && !*share_land_type && !*from_all && selection.is_none() && search_also.is_empty()
                    && matches!(to,CardDest::Battlefield{tapped:false})
                    && !cards.is_empty() && cards.iter().all(|s|s.noted==Some(true)
                        && matches!(s.types.as_slice(),[kind] if card_model::KeepByType::PERMANENT_TYPES.contains(kind)));
            let linked = matches!(count,Amount::Noted(n) if n.is_empty())
                && matches!(&mode.effect,Effect::Seq(steps)
                        if matches!(steps.as_slice(),[Effect::Note(first),pick] if pick==e &&
                            matches!(first.as_ref(),Effect::ExileTop{who:PlayerRef::You,count:Amount::Fixed(1..)})));
            let temporary = *count == Amount::Fixed(1)
                && matches!(cards,[s] if s.types==[CardType::Creature])
                && self.temporary_exiled_entry();
            if !eligible || !(linked || temporary) {
                p("an optional entry from exile requires permanent cards in this ability's exiled group".into());
            }
        }
        if *gain_control && *to != CardDest::AttackDefenderOrWalker {
            let search = *from == CardZone::Library
                && matches!(who, PlayerRef::Target(_))
                && *by == Picker::Player(PlayerRef::You)
                && *count == Amount::Fixed(1)
                && !must
                && *shuffle
                && !*optional
                && !cards.is_empty()
                && cards.iter().all(|s| {
                    !s.types.is_empty()
                        && s.types
                            .iter()
                            .all(|t| card_model::KeepByType::PERMANENT_TYPES.contains(t))
                        && s.noted.is_none()
                });
            let exiled = *from == CardZone::Exile
                && *who == PlayerRef::TriggeringPlayer
                && *by == Picker::Player(PlayerRef::You)
                && *count == Amount::Fixed(1)
                && *must
                && !*shuffle
                && !*optional
                && !*share_land_type
                && !*from_all
                && selection.is_none()
                && matches!(cards,[s] if s.noted==Some(true)
                        && matches!(s.types.as_slice(),[kind] if card_model::KeepByType::PERMANENT_TYPES.contains(kind)))
                && matches!(&mode.effect,Effect::Seq(steps)
                        if matches!(steps.as_slice(),[Effect::Note(first),pick] if pick==e &&
                            matches!(first.as_ref(), Effect::ExileTop{who:PlayerRef::TriggeringPlayer,count:Amount::Fixed(1..)})));
            if (*from != CardZone::Graveyard && !search && !exiled)
                || !matches!(to, CardDest::Battlefield { .. })
            {
                p("specified controller requires a graveyard return, targeted library search or a choice from the exiled group".into());
            }
        }
        if let Some(
            card_model::CardSelectionRule::DivideDistinct(n)
            | card_model::CardSelectionRule::DivideDistinctLands(n),
        ) = selection
        {
            if matches!(
                selection,
                Some(card_model::CardSelectionRule::DivideDistinctLands(_))
            ) && !matches!(cards,[s] if s.types==[CardType::Land])
            {
                p(
                    "putting the remaining cards onto the battlefield requires a land search"
                        .into(),
                );
            }
            if *from != CardZone::Library
                || *to != CardDest::Stay
                || *n == 0
                || !matches!(count,Amount::Fixed(limit) if limit>n)
                || !*shuffle
                || *optional
                || !matches!(e, Effect::ChooseCards { reveal: true, .. })
                || !matches!(cards,[s] if s.types.len()==1 && *s==card_model::Selector{types:s.types.clone(),..Default::default()})
                || !mode.targets.is_empty()
                || !mode.groups.is_empty()
                || e != &mode.effect
            {
                p("opponent division requires a single untargeted typed search, reveal and shuffle".into());
            }
        } else if *selection == Some(card_model::CardSelectionRule::DividePair) {
            if *from != CardZone::Library
                || *to != CardDest::Stay
                || *count != Amount::Fixed(2)
                || !*shuffle
                || !*optional
                || !matches!(e, Effect::ChooseCards { reveal: true, .. })
                || !matches!(cards,[s] if s.not_name.is_some() && *s==card_model::Selector{not_name:s.not_name.clone(),..Default::default()})
                || !mode.targets.is_empty()
                || !mode.groups.is_empty()
                || e != &mode.effect
            {
                p("a divided pair requires a single optional untargeted search, reveal and shuffle".into());
            }
        } else {
            self.destination(to, p);
        }
        self.player(who, p);
        self.amount(count, p);
        cards.iter().for_each(|s| selector(s, p));
        self.picker(by, shown, *from, p);
    }

    pub(super) fn dig(&self, args: Dig<'_>, p: &mut dyn FnMut(String)) {
        let Self { e, mode, has_x, .. } = *self;
        let Dig {
            note_revealed,
            attach_equipment,
            entry_counters,
            who,
            count,
            cards,
            to,
            rest,
            reveal,
            reveal_taken,
            take,
            rest_random,
        } = args;

        use card_model::{CardDest, Take};
        if *note_revealed
            && (!*reveal
                || *who != PlayerRef::You
                || *to != CardDest::Hand
                || *rest != CardDest::Graveyard
                || !matches!(&mode.effect,Effect::Seq(parts)
                    if matches!(parts.as_slice(),[Effect::Note(dig), Effect::CreateToken {
                        count: Amount::NotedInGraveyard(None), ..
                    }] if dig.as_ref()==e)))
        {
            p(
                "a revealed group requires a public hand choice and a graveyard-count reward"
                    .into(),
            );
        }
        if let Take::AllIfCastOutsideHand { ordinary } = take
            && (*ordinary == 0
                || !matches!(count, Amount::Fixed(n) if n>ordinary)
                || *who != PlayerRef::You
                || *to != CardDest::Hand
                || *rest != CardDest::LibraryBottom
                || !cards.is_empty()
                || *rest_random
                || *reveal
                || *reveal_taken
                || *note_revealed
                || *attach_equipment
                || entry_counters.is_some()
                || !mode.targets.is_empty()
                || !mode.groups.is_empty()
                || &mode.effect != e)
        {
            p("taking all after casting outside your hand requires an untargeted private look and an ordered bottom".into());
        }
        if let Take::Variable { number, .. } = take {
            let supported = match number.as_ref() {
                Amount::X | Amount::IfKicked { .. } => true,
                Amount::IfAtLeast { test, .. } => matches!(
                    test.as_ref(),
                    Amount::Count(_)
                        | Amount::CardsIn {
                            zone: card_model::CardZone::Graveyard,
                            ..
                        }
                        | Amount::InGraveyards {
                            what: card_model::GraveyardProperty::Represented,
                            ..
                        }
                ),
                _ => false,
            };
            if !supported
                || *who != PlayerRef::You
                || !matches!(to, CardDest::Hand | CardDest::Battlefield { .. })
                || !matches!(rest, CardDest::LibraryBottom | CardDest::Graveyard)
            {
                p("unsupported variable library selection".into());
            }
            self.amount(number, p);
        }
        if *attach_equipment
            && (*who != PlayerRef::You
                || *take != Take::UpTo(1)
                || *reveal
                || *reveal_taken
                || !*rest_random
                || *rest != CardDest::LibraryBottom
                || !matches!(to, CardDest::Battlefield { .. })
                || entry_counters.is_some()
                || cards.is_empty()
                || cards.iter().any(|sel| {
                    sel.subtypes.is_empty()
                        || sel
                            .subtypes
                            .iter()
                            .any(|t| !matches!(t.as_str(), "Aura" | "Equipment"))
                }))
        {
            p("unsupported attachment after a library choice".into());
        }
        if let Some(bonus) = entry_counters
            && (bonus.number == 0
                || *who != PlayerRef::You
                || *take != Take::UpTo(1)
                || *reveal
                || *reveal_taken
                || !*rest_random
                || *rest != CardDest::LibraryBottom
                || !matches!(to, CardDest::Battlefield { .. })
                || cards.is_empty()
                || cards
                    .iter()
                    .any(|sel| sel.types != [card_model::CardType::Creature]))
        {
            p("unsupported entry bonus on a library choice".into());
        }
        if matches!(take, Take::TotalManaValue(_))
            && (*who != PlayerRef::You
                || cards.is_empty()
                || *reveal
                || *reveal_taken
                || !*rest_random
                || !matches!(to, CardDest::Battlefield { .. })
                || *rest != CardDest::LibraryBottom)
        {
            p(
                "a total mana value look requires private battlefield choices and a random bottom"
                    .into(),
            );
        }
        if let Take::OneOrBothAtX(threshold)=take
                && (*threshold==0 || *who!=PlayerRef::You || !has_x
                    || !matches!(count,Amount::Calc(base,card_model::Calc::Plus(1)) if **base==Amount::X)
                    || !*reveal||*reveal_taken||!*rest_random||*to!=CardDest::Hand||*rest!=CardDest::LibraryBottom
                    || cards.len()!=2 || cards[0]==cards[1]
                    || cards.iter().any(|s|!matches!(s.types.as_slice(),[kind] if card_model::KeepByType::PERMANENT_TYPES.contains(kind))
                    || *s!=(card_model::Selector{types:s.types.clone(),..Default::default()}))){
                p("a shared destination requires two permanent categories and an X reveal".into());
            }
        if *take == Take::OnePerKind
            && (!matches!(who, PlayerRef::Each | PlayerRef::You)
                || cards.len() < 2
                || *reveal == *reveal_taken
                || !matches!(to, CardDest::Hand | CardDest::Battlefield { tapped: false })
                || *to != CardDest::Hand && (!*reveal || *who != PlayerRef::You)
                || !matches!(rest, CardDest::LibraryBottom | CardDest::Graveyard)
                || *rest == CardDest::Graveyard && (!*reveal || *rest_random)
                || *who == PlayerRef::Each && (!*rest_random || *reveal))
        {
            p("unsupported groups or destinations for a choice per kind".into());
        }
        let battlefield_look = matches!(to, CardDest::Battlefield { .. })
            && *who == PlayerRef::You
            && !*reveal
            && !*reveal_taken
            && !*rest_random
            && (*take == Take::Any
                || *take == Take::UpTo(1) && *count == card_model::Amount::Fixed(1));
        // D-933. A public reveal stays visible until the shuffle.
        let shuffled_reveal = matches!(to, CardDest::Battlefield { .. })
            && *who == PlayerRef::You
            && *reveal
            && !*reveal_taken
            && !*rest_random
            && *take == Take::UpTo(1)
            && !cards.is_empty()
            && matches!(&mode.effect,Effect::Seq(steps)
                    if matches!(steps.as_slice(),[dig,Effect::Shuffle { who: PlayerRef::You }] if dig==e));
        if *take == Take::MatchOrOptionalRest
            && (*who != PlayerRef::You
                || *count != Amount::Fixed(1)
                || !*reveal
                || *note_revealed
                || cards.is_empty()
                || *to != CardDest::Hand
                || *rest != CardDest::Graveyard
                || *rest_random)
        {
            p(
                "optional graveyard move requires one public card and a mandatory hand match"
                    .into(),
            );
        }
        if *take == Take::AnyThenRest
            && (*who != PlayerRef::You
                || *reveal
                || *reveal_taken
                || *note_revealed
                || *attach_equipment
                || entry_counters.is_some()
                || !matches!(to, CardDest::Battlefield { .. })
                || *rest != CardDest::Graveyard
                || *rest_random
                || cards.is_empty()
                || !mode.targets.is_empty()
                || !mode.groups.is_empty()
                || &mode.effect != e)
        {
            p(
                "ordered permanent selection requires a private look followed by a graveyard move"
                    .into(),
            );
        }
        if *take == Take::OneWithoutSharedCreatureType
            && (*count != Amount::EnteringManaValue
                || *who != PlayerRef::You
                || *reveal
                || !*reveal_taken
                || *attach_equipment
                || entry_counters.is_some()
                || *note_revealed
                || *to != CardDest::Hand
                || *rest != CardDest::LibraryBottom
                || !*rest_random
                || !mode.targets.is_empty()
                || !mode.groups.is_empty()
                || &mode.effect != e
                || cards
                    != [card_model::Selector {
                        types: vec![CardType::Creature],
                        ..Default::default()
                    }])
        {
            p("unshared creature type requires a private entry look and optional reveal into hand".into());
        }
        if *take == Take::OneThenLands
            && (*count != Amount::TriggeringAmount
                || *reveal
                || *reveal_taken
                || *attach_equipment
                || entry_counters.is_some()
                || *note_revealed
                || *to != CardDest::Hand
                || *rest != CardDest::Graveyard
                || *rest_random
                || *who != PlayerRef::You
                || !cards.is_empty())
        {
            p("taking a card then lands needs a single private look at the event count".into());
        }
        if matches!(take, Take::OpponentPicksOne(_))
            && (*count != Amount::Fixed(2)
                || !*reveal
                || *reveal_taken
                || *attach_equipment
                || entry_counters.is_some()
                || *note_revealed
                || *to != CardDest::Hand
                || *rest != CardDest::Exile
                || *rest_random
                || *who != PlayerRef::You
                || !cards.is_empty())
        {
            p("an opponent picks one of two revealed cards for your hand and the other goes to exile".into());
        }
        if *take == Take::OneUnderYourControl
            && (*count != Amount::X
                || !*reveal
                || *reveal_taken
                || *attach_equipment
                || *note_revealed
                || entry_counters.is_some()
                || *to != (CardDest::Battlefield { tapped: false })
                || !*rest_random
                || *rest != CardDest::LibraryBottom
                || *who != PlayerRef::Target(0)
                || mode.targets != [TargetFilter::Opponent]
                || !mode.groups.is_empty()
                || cards != [card_model::Selector::nonland_permanent_up_to_x()])
        {
            p("choosing a permanent under your control requires one opponent and a public, mana-value limited reveal".into());
        }
        if *take == Take::MatchOrBottom
            && (*who != PlayerRef::You
                || *count != Amount::Fixed(1)
                || !*reveal
                || *reveal_taken
                || !matches!(
                    *to,
                    CardDest::Battlefield { tapped: false } | CardDest::Hand
                )
                || *rest != CardDest::Stay
                || *rest_random
                || !matches!(cards,[s] if !s.types.is_empty() && (*to==CardDest::Hand || s.types.len()==1)
                        && s.types.iter().all(|t|matches!(t,CardType::Creature|CardType::Land|CardType::Enchantment|CardType::Artifact|CardType::Planeswalker|CardType::Battle))))
        {
            p("optional bottom requires one revealed card and a permanent type filter".into());
        }
        if *rest == CardDest::Stay
            && *take != Take::MatchOrBottom
            && !shuffled_reveal
            && !battlefield_look
            && mode.effect.scry_attack_grants().is_none()
            && (*count != card_model::Amount::Fixed(1)
                || *to != CardDest::Hand
                || *who != PlayerRef::You
                || *reveal
                || !*reveal_taken
                || *rest_random
                || *take != Take::UpTo(1))
        {
            p("unsupported look or reveal with cards left in place".into());
        }
        self.destination(to, p);
        if *rest != CardDest::Stay {
            self.destination(rest, p);
        }
        self.player(who, p);
        self.amount(count, p);
        cards.iter().for_each(|s| selector(s, p));
    }

    pub(super) fn dig_until(
        &self,
        until: &[card_model::Selector],
        a: &card_model::Amount,
        found_to: &card_model::CardDest,
        rest_to: &card_model::CardDest,
        p: &mut dyn FnMut(String),
    ) {
        let Self { e, mode, .. } = *self;
        self.amount(a, p);
        if until.is_empty() {
            p("DigUntil needs what it reveals until".into());
        }
        if let Effect::DigUntil {
            who: PlayerRef::TriggeringPlayer,
            gain_control: true,
            ..
        } = e
        {
            if !matches!(
                e,
                Effect::DigUntil {
                    share_target_type: false,
                    share_dying_creature_type: false,
                    count: Amount::Fixed(1),
                    found_to: card_model::CardDest::Battlefield { tapped: false },
                    rest_to: card_model::CardDest::Graveyard,
                    on_decline: None,
                    shuffle: false,
                    rest_random: false,
                    ..
                }
            ) || *until
                != [card_model::Selector {
                    types: vec![CardType::Creature],
                    ..Default::default()
                }]
                || !mode.targets.is_empty()
                || !mode.groups.is_empty()
                || e != &mode.effect
            {
                p("a triggering player's reveal needs one creature to the battlefield followed by a graveyard remainder".into());
            }
        } else if let Effect::DigUntil {
            who,
            gain_control,
            rest_random,
            shuffle,
            on_decline,
            ..
        } = e
            && (*gain_control || matches!(who, PlayerRef::Target(_)))
            && (*who != PlayerRef::Target(0)
                || !matches!(
                    mode.targets.as_slice(),
                    [TargetFilter::Player | TargetFilter::Opponent]
                )
                || !mode.groups.is_empty()
                || *rest_random
                || *shuffle
                || on_decline.is_some()
                || *rest_to != card_model::CardDest::Graveyard
                || *until
                    != [card_model::Selector {
                        types: vec![CardType::Land],
                        ..Default::default()
                    }]
                || !matches!(
                    (gain_control, found_to, a),
                    (false, card_model::CardDest::Graveyard, Amount::Fixed(1..))
                        | (
                            true,
                            card_model::CardDest::Battlefield { tapped: true },
                            Amount::Fixed(1)
                        )
                ))
        {
            p("targeted reveal requires one player, a positive land count and a graveyard remainder".into());
        }
        if let Effect::DigUntil {
            share_dying_creature_type: true,
            ..
        } = e
            && (!matches!(
                e,
                Effect::DigUntil {
                    who: PlayerRef::You,
                    share_target_type: false,
                    on_decline: None,
                    rest_random: true,
                    shuffle: false,
                    ..
                }
            ) || *a != Amount::Fixed(1)
                || *found_to != card_model::CardDest::Hand
                || *rest_to != card_model::CardDest::LibraryBottom
                || *until
                    != [card_model::Selector {
                        types: vec![CardType::Creature],
                        ..Default::default()
                    }])
        {
            p("a reveal sharing a dying creature's type needs one creature to hand and a randomized remainder".into());
        }
        if let Effect::DigUntil {
            share_target_type: true,
            who,
            rest_random,
            shuffle,
            ..
        } = e
            && (*who != PlayerRef::ControllerOf(0)
                || !matches!(mode.targets.as_slice(), [TargetFilter::Permanent(_)])
                || !mode.groups.is_empty()
                || *a != Amount::Fixed(1)
                || *found_to != (card_model::CardDest::Battlefield { tapped: false })
                || *rest_to != card_model::CardDest::LibraryBottom
                || !*rest_random
                || *shuffle
                || !matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.as_slice(),
                        [Effect::Destroy{what:ObjRef::Target(0)},Effect::DigUntil{share_target_type:true,..}])))
        {
            p("shared type reveal needs the controller of one targeted permanent after destruction".into());
        }
        if let Effect::DigUntil {
            who,
            on_decline: Some(dest),
            share_target_type,
            rest_random,
            shuffle,
            ..
        } = e
            && (*who != PlayerRef::You
                || *share_target_type
                || !matches!(found_to, card_model::CardDest::Battlefield { .. })
                || *rest_to != card_model::CardDest::LibraryBottom
                || rest_random == shuffle
                || !(dest == rest_to
                    || *dest == card_model::CardDest::Hand && *a == Amount::Fixed(1)))
        {
            p("optional reveal needs your battlefield entry and a randomized remainder".into());
        }
        self.destination(found_to, p);
        self.destination(rest_to, p);
    }

    pub(super) fn behold_untap_found(&self, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if !mode.targets.is_empty()
            || !matches!(&mode.effect, Effect::Seq(effects)
                if matches!(effects.as_slice(), [Effect::Note(first),Effect::BeholdUntapFound(_)]
                    if matches!(first.as_ref(),Effect::ChooseCards{
                        who:PlayerRef::You,from:card_model::CardZone::Library,
                        to:card_model::CardDest::Battlefield{tapped:true},
                        count:Amount::Fixed(1),shuffle:true,cards,..
                    } if matches!(cards.as_slice(), [card] if card.types==[card_model::CardType::Land]))))
        {
            p("behold to untap requires a single tapped land search".into());
        }
    }
}
