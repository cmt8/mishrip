//! Target positions, players and destinations shared by multiple instructions.

use super::{
    Amount, Effect, EffectCheck, ObjRef, PlayerRef, TargetFilter, TargetRead, TargetRef,
    amounts_of_targets,
};

impl<'a> EffectCheck<'a> {
    // Amounts read off a target, or off a particular player.
    pub(super) fn target_reads(&self, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        let (mut targets_read, mut hands) = (Vec::new(), Vec::new());
        amounts_of_targets(e, &mut targets_read, &mut hands);
        for (i, read) in targets_read {
            if read == TargetRead::CastPayment {
                if !matches!(
                    mode.targets.get(i as usize),
                    Some(TargetFilter::Spell | TargetFilter::SpellMatching(_))
                ) {
                    p(format!(
                        "Amount::ManaSpentOnTarget({i}) requires a spell target"
                    ));
                }
                continue;
            }
            // D-617, CR 202.3, 608.2h. Even without a controller, a targeted
            // card in a graveyard has a known mana value (D-611).
            if read == TargetRead::ManaValue
                && matches!(
                    mode.targets.get(i as usize),
                    Some(TargetFilter::CardInGraveyard { .. })
                )
            {
                continue;
            }
            self.of_object("Amount::OfTarget", i, p);
        }
        for who in hands {
            match who {
                group if group.may_refer_to_many() => {
                    p("a player count must refer to one player".into())
                }
                other => self.player(&other, p),
            }
        }
    }

    pub(super) fn slot(&self, t: &TargetRef) -> Option<&'a TargetFilter> {
        let mode = self.mode;
        match t {
            TargetRef::Target(i) => mode.targets.get(*i as usize),
            TargetRef::Players(_)
            | TargetRef::Object(_)
            | TargetRef::AttackDestination
            | TargetRef::EventRecipient
            | TargetRef::OtherCreaturesAndPlayers => None,
        }
    }

    // "Its controller", "its power": of a target that is a spell or a permanent.
    pub(super) fn of_object(&self, what: &str, i: u8, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        match mode.targets.get(i as usize) {
            Some(
                TargetFilter::Player | TargetFilter::Opponent | TargetFilter::PlayerOtherThanCaster,
            ) => p(format!("{what}({i}) refers to a player target")),
            Some(
                TargetFilter::CardInGraveyard { .. }
                | TargetFilter::EventPlayersGraveyard { .. }
                | TargetFilter::OtherGraveyardCreatureAtMostDyingPower { .. }
                | TargetFilter::CreaturePowerAtMostX {
                    your_graveyard: true,
                },
            ) => p(format!(
                "{what}({i}): a card in a graveyard has no controller"
            )),
            Some(_) => {}
            None => p(format!("{what}({i}) has no target slot")),
        }
    }

    pub(super) fn player(&self, r: &PlayerRef, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        match r {
            PlayerRef::OpponentsOfDepartedController
                if !matches!(e,
                    Effect::Draw { who, amount: Amount::Fixed(1..) }
                    | Effect::GainLife { who, amount: Amount::Fixed(1..) }
                    | Effect::LoseLife { who, amount: Amount::Fixed(1..) } if who == r
                ) =>
            {
                p("opponents of a departed controller require a fixed draw or life change".into())
            }
            PlayerRef::Target(i) => match mode.targets.get(*i as usize) {
                Some(f) if f.allows_players() => {}
                Some(f) => p(format!("PlayerRef::Target({i}) refers to a {f:?} target")),
                None => p(format!("PlayerRef::Target({i}) has no target slot")),
            },
            PlayerRef::TargetOrController(i)
                if !mode.groups.is_empty()
                    || !matches!(
                        mode.targets.get(*i as usize),
                        Some(TargetFilter::AnyTarget | TargetFilter::PlayerOr(_))
                    ) =>
            {
                p(
                    "a targeted player or permanent's controller requires a mixed target slot"
                        .into(),
                )
            }
            PlayerRef::ControllerOf(i) => self.of_object("PlayerRef::ControllerOf", *i, p),
            PlayerRef::OwnerOf(i) => self.of_object("PlayerRef::OwnerOf", *i, p),
            _ => {}
        }
    }

    // D-117: one player picks (not "each player"); a hand is shown only from a hand, and
    // only to a picker; nobody looks at what is picked at random.
    pub(super) fn picker(
        &self,
        by: &card_model::Picker,
        shown: &card_model::HandShown,
        from: card_model::CardZone,
        p: &mut dyn FnMut(String),
    ) {
        use card_model::{HandShown, Picker};
        if let Picker::Player(r) = by {
            match r {
                group if group.may_refer_to_many() => p("cards picked by several players".into()),
                other => self.player(other, p),
            }
        }
        match (shown, by, from) {
            (HandShown::No, _, _) => {}
            (_, _, z) if z != card_model::CardZone::Hand => {
                p("a hand shown for another zone".into())
            }
            (HandShown::LookedAt, Picker::Owner | Picker::Random, _) => {
                p("a hand looked at by nobody else".into())
            }
            (_, Picker::Random, _) => p("a hand revealed for a random pick".into()),
            _ => {}
        }
    }

    pub(super) fn destination(&self, d: &card_model::CardDest, p: &mut dyn FnMut(String)) {
        let Self { e, mode, .. } = *self;
        if *d == card_model::CardDest::Stay {
            p("cards left where they are, outside a noted search".into());
        }
        if *d == card_model::CardDest::AttackDefenderOrWalker && e != &Effect::borrow_attacker() {
            p("an attacker from the defending player's hand requires one optional private selection".into());
        }
        if matches!(d, card_model::CardDest::BattlefieldAttacking { .. })
            && !matches!(e, Effect::PutInto {
                what: ObjRef::ThisCard,
                to:card_model::CardDest::BattlefieldAttacking {fixed_defender:false},
                shuffle:false,controller:None,counters,transformed:false,below:0,entering
            } if counters.iter().all(|(_,n)|*n>0) && entering.is_empty()
                && matches!(&mode.effect,Effect::Pay{paid,..} if paid.as_ref()==e))
            && !(matches!(e, Effect::PutInto {
                what: ObjRef::Target(0),
                to:card_model::CardDest::BattlefieldAttacking {fixed_defender:false},
                shuffle:false,controller:None,counters,transformed:false,below:0,entering
            } if counters.is_empty() && entering.is_empty())
                && mode.groups.is_empty()
                && matches!(mode.targets.as_slice(), [TargetFilter::CardInGraveyard{whose:card_model::Who::You,cards}]
                    if cards.types == [card_model::CardType::Creature])
                && (&mode.effect == e
                    || matches!(&mode.effect,Effect::Pay{who: PlayerRef::You, paid,..}
                    if paid.as_ref()==e)))
            && e.attacking_hand_subtype().is_none()
            && !matches!(e,Effect::ChooseCards {
                selection:Some(card_model::CardSelectionRule::AttackIfType(kind)),..
            } if *e == Effect::conditional_hand_attacker(*kind))
            && !mode.returns_attacking_damaged_player()
            && mode.returning_attacker_grant().is_none()
            && !(matches!(e, Effect::Dig { .. })
                && (mode.effect.attacking_look().is_some()
                    || mode.effect.scry_attack_grants().is_some()))
            && !matches!(e,Effect::DigUntil {
                who:PlayerRef::You, count:Amount::Fixed(1), until,
                found_to:card_model::CardDest::BattlefieldAttacking{fixed_defender:false},
                rest_to:card_model::CardDest::LibraryBottom, rest_random:true,
                on_decline:None, share_target_type:false,share_dying_creature_type:false,gain_control:false,shuffle:false
            } if e==&mode.effect && mode.targets.is_empty() && mode.groups.is_empty()
                && *until==[card_model::Selector{types:vec![card_model::CardType::Creature],..Default::default()}])
            && !matches!(e, Effect::ChooseCards {
                who: PlayerRef::You,
                from: card_model::CardZone::Hand,
                count: Amount::Fixed(1),
                by: card_model::Picker::Owner,
                shown: card_model::HandShown::No,
                must: false,
                shuffle: false,
                selection: None,
                optional: false,
                reveal: false,
                from_all: false,
                gain_control: false,
                cards, ..
            } if !cards.is_empty() && cards.iter().all(|s| s.types.contains(&card_model::CardType::Creature)))
        {
            p("an attacking entry needs a supported single-creature selection or graveyard return".into());
        }
        if let card_model::CardDest::BattlefieldWithCounters { number, .. } = d
            && (*number == 0
                || !matches!(
                    e,
                    Effect::ChooseCards {
                        from: card_model::CardZone::Library,
                        who: PlayerRef::You | PlayerRef::ControllerOf(_),
                        count: Amount::Fixed(1),
                        by: card_model::Picker::Owner,
                        ..
                    } | Effect::ChooseCards {
                        from: card_model::CardZone::Graveyard,
                        who: PlayerRef::You,
                        count: Amount::Fixed(1),
                        by: card_model::Picker::Owner,
                        ..
                    }
                ) && !matches!(e, Effect::ChooseCards {
                    from: card_model::CardZone::Hand, who: PlayerRef::You,
                    count: Amount::Fixed(1), by: card_model::Picker::Owner, search_also, ..
                    } if search_also.as_slice() == [card_model::CardZone::Graveyard])
                    && !matches!(e, Effect::Dig {
                    who: PlayerRef::You, take: card_model::Take::UpTo(1), to, rest,
                    entry_counters: None, attach_equipment: false, ..
                } if to == d && !matches!(rest, card_model::CardDest::BattlefieldWithCounters { .. })))
        {
            p(
                "additional entry counters require one card from a library, your graveyard or your hand and graveyard"
                    .into(),
            );
        }
    }

    // D-296. A spell may be moved off the stack, but a spell
    // target never qualifies an instruction to destroy a permanent.
    pub(super) fn moves_spell(&self, r: &ObjRef) -> bool {
        let ObjRef::Target(i) = r else {
            return false;
        };
        match self.mode.targets.get(usize::from(*i)) {
            Some(
                TargetFilter::Spell
                | TargetFilter::SpellMatching(_)
                | TargetFilter::SpellOrPermanent { .. },
            ) => true,
            // D-2463. Only the library moves are validated for a
            // single alternative that also includes graveyard cards.
            Some(TargetFilter::SpellNonlandPermanentOrGraveyardCard) => {
                matches!(self.e, Effect::PutInto { .. })
            }
            _ => false,
        }
    }

    pub(super) fn obj(&self, r: &ObjRef, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        if let ObjRef::Target(i) = r {
            match mode.targets.get(*i as usize) {
                Some(f) if f.allows_permanents() => {}
                Some(f) => p(format!("ObjRef::Target({i}) refers to a {f:?} target")),
                None => p(format!("ObjRef::Target({i}) has no target slot")),
            }
        }
    }
}
