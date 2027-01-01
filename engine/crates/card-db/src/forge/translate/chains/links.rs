//! Join related instructions after target validation, including searches and self-replacements.

use super::super::{Chain, ModeInput, Tx, return_instead};
use card_model::{
    Amount, CardDest, CardType, CardZone, Cmp, Condition, ContinuousEffect, DelayWindow, Effect,
    ObjRef, Picker, PlayerRef,
};

/// A private look can also leave cards in place. Only an unfinished
/// search for cards in the library requires a later shuffle.
fn holds_search_results(e: &Effect) -> bool {
    crate::rules::Rules::of(e).has(|action| {
        matches!(
            action,
            Effect::ChooseCards {
                from: CardZone::Library,
                to: CardDest::Stay,
                ..
            }
        )
    })
}

/// The same operation must search the library and shuffle it.
/// A shuffle on a different move does not finish this search.
fn shuffles_searched_library(e: &Effect) -> bool {
    crate::rules::Rules::of(e).has(|action| {
        matches!(
            action,
            Effect::ChooseCards {
                from: CardZone::Library,
                shuffle: true,
                ..
            } | Effect::MoveAll {
                from: CardZone::Library,
                shuffle: true,
                ..
            }
        )
    })
}

impl<'a> Tx<'a> {
    pub(super) fn link_chain(&mut self, input: ModeInput<'a, '_>, chain: &mut Chain) -> Option<()> {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        if chain.return_choice {
            let Some(choice) = return_instead(&chain.effects) else {
                self.block("ChangeZone:graveyard destinations without complementary conditions");
                return None;
            };
            chain.effects = vec![choice];
        }
        // D-2312, CR 603.2e, 603.12. A reflexive trigger for power
        // *becoming* N this way requires both sides of the transition.
        // The initial test excludes an unchanged value (including LKI).
        if first.head() == Some(("AB", "Pump"))
            && (self.oracle_says("when its power becomes ")
                || matches!(chain.effects.as_slice(), [Effect::Apply { what: ObjRef::This, .. },
                    Effect::If { test:Condition::Compare { amount:Amount::SourcePower, .. }, then }]
                    if matches!(**then,Effect::DelayedTrigger {window:DelayWindow::Reflexive,..})))
        {
            if let [
                pump @ Effect::Apply {
                    what: ObjRef::This,
                    effects,
                    until_end_of_turn: true,
                },
                check @ Effect::If {
                    test:
                        test @ Condition::Compare {
                            amount: Amount::SourcePower,
                            cmp: Cmp::Exactly,
                            n,
                        },
                    then,
                },
            ] = chain.effects.as_slice()
                && matches!(effects.as_slice(), [ContinuousEffect::ModifyPT(1.., 0)])
                && matches!(
                    **then,
                    Effect::DelayedTrigger {
                        window: DelayWindow::Reflexive,
                        ..
                    }
                )
                && !triggered
                && !priced_mode
                && root == "AB"
                && !self.in_effect
                && !self.in_delayed
                && self.granting == 0
                && self.permanent()
                && chain.targets.is_empty()
                && *n > 0
                && self.oracle_says(&format!("when its power becomes {n} this way,"))
            {
                chain.effects = vec![Effect::IfElse {
                    test: test.clone(),
                    then: Box::new(pump.clone()),
                    otherwise: Box::new(Effect::Seq(vec![pump.clone(), check.clone()])),
                }];
            } else {
                self.block("Pump:unsupported power transition");
                return None;
            }
        }
        // D-1653. A draw can itself be replaced. Decide which
        // players will lose life before performing either instruction
        // of the self-replacement (CR 614.15).
        if let [
            draw @ Effect::Draw {
                who: PlayerRef::You,
                ..
            },
            Effect::If {
                test:
                    Condition::Compare {
                        amount,
                        cmp: Cmp::Exactly,
                        n: 0,
                    },
                then: you,
            },
            Effect::If {
                test:
                    Condition::Compare {
                        amount: same,
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                then: them,
            },
        ] = chain.effects.as_slice()
            && chain.targets.is_empty()
            && amount == same
            && matches!(amount,Amount::IfAtLeast { test, at_least:1,then:1,otherwise:0 } if **test==Amount::Void)
            && matches!(
                you.as_ref(),
                Effect::LoseLife {
                    who: PlayerRef::You,
                    ..
                }
            )
            && matches!(
                them.as_ref(),
                Effect::LoseLife {
                    who: PlayerRef::EachOpponent,
                    ..
                }
            )
            && self.oracle_says("instead you draw")
        {
            let sequence = |loss: &Effect| Box::new(Effect::Seq(vec![draw.clone(), loss.clone()]));
            chain.effects = vec![Effect::IfElse {
                test: Condition::Compare {
                    amount: Amount::Void,
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
                then: sequence(them),
                otherwise: sequence(you),
            }];
        }
        // CR 608.2c, 614.15. A self-replacement chooses one
        // instruction, even if that instruction would change
        // whether its controller has the city's blessing.
        if let [
            Effect::If {
                test:
                    Condition::Compare {
                        amount,
                        cmp: Cmp::Exactly,
                        n: 0,
                    },
                then: otherwise,
            },
            Effect::If {
                test:
                    Condition::Compare {
                        amount: same,
                        cmp: Cmp::Exactly,
                        n: 1,
                    },
                then,
            },
        ] = chain.effects.as_slice()
            && chain.targets.is_empty()
            && amount == same
            && matches!(amount,Amount::IfAtLeast { test, at_least:1,then:1,otherwise:0 } if **test == Amount::CitysBlessing)
            && self.oracle_says("if you have the city's blessing, instead")
        {
            chain.effects = vec![Effect::IfElse {
                test: Condition::Compare {
                    amount: Amount::CitysBlessing,
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
                then: then.clone(),
                otherwise: otherwise.clone(),
            }];
        }
        // The link that moved the target a later link refers to: noted (the only thing
        // the chain notes).
        if chain.note_moved_target.get() {
            let Some((i, _)) = chain.target_moved else {
                unreachable!("set only with a moved target")
            };
            let plain = matches!(
                chain.effects.get(i),
                Some(
                    Effect::Exile {
                        what: ObjRef::Target(_)
                    } | Effect::ReturnToBattlefield {
                        what: ObjRef::Target(_)
                    } | Effect::PutInto {
                        what: ObjRef::Target(_),
                        ..
                    }
                )
            );
            if !plain
                || crate::rules::Rules::of(&chain.effects).has(|e| matches!(e, Effect::Note(_)))
            {
                self.block("defined:Targeted after it moved");
                return None;
            }
            let e = chain.effects[i].clone();
            chain.effects[i] = Effect::Note(Box::new(e));
        }
        // D-941. A search for one instant or sorcery card immediately
        // followed by a free cast and an explicit shuffle. "Cast that
        // card" permits a different legal spell face, not playing a land.
        let search_cast = if let [
            Effect::Note(search),
            Effect::PlayNow {
                from: card_model::PlaySource::Objects(ObjRef::Noted),
                cast_only,
                spells,
                free: true,
                optional: false,
                count: Some(1),
            },
            Effect::Shuffle {
                who: PlayerRef::You,
            },
        ] = chain.effects.as_mut_slice()
            && spells.is_empty()
            && let Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Library,
                count: Amount::Fixed(1),
                cards,
                to: CardDest::Stay,
                by: Picker::Owner,
                must: false,
                shuffle: false,
                optional: false,
                ..
            } = search.as_ref()
            && !cards.is_empty()
            && cards
                .iter()
                .all(|s| matches!(s.types.as_slice(), [CardType::Instant | CardType::Sorcery]))
        {
            *cast_only = true;
            true
        } else {
            false
        };
        // Other cards a search leaves in the library must be
        // shuffled away by a later search of that library.
        if !search_cast
            && let Some(i) = chain.effects.iter().position(holds_search_results)
            && !chain.effects[i + 1..].iter().any(shuffles_searched_library)
        {
            self.block("remember:found cards not shuffled away");
            return None;
        }

        Some(())
    }
}
#[test]
fn search_and_shuffle_must_belong_to_the_same_instruction() {
    let movement = |from, shuffle| Effect::MoveAll {
        from,
        shuffle,
        whose: PlayerRef::You,
        cards: vec![],
        to: CardDest::Graveyard,
        controller: None,
        stat: None,
        random_bottom: false,
    };
    let unrelated = Effect::Seq(vec![
        movement(CardZone::Library, false),
        movement(CardZone::Hand, true),
    ]);
    assert!(!shuffles_searched_library(&unrelated));
    assert!(shuffles_searched_library(&Effect::Seq(vec![movement(
        CardZone::Library,
        true
    )])));
}

#[test]
fn keeping_the_rest_on_top_is_not_an_unfinished_search() {
    let look = Effect::Dig {
        who: PlayerRef::You,
        count: Amount::Fixed(1),
        reveal: false,
        take: card_model::Take::UpTo(1),
        cards: vec![],
        to: CardDest::Hand,
        note_revealed: false,
        attach_equipment: false,
        entry_counters: None,
        reveal_taken: false,
        rest: CardDest::Stay,
        rest_random: false,
    };
    assert!(!holds_search_results(&look));
    let search = Effect::ChooseCards {
        who: PlayerRef::You,
        from: CardZone::Library,
        cards: vec![],
        count: Amount::Fixed(1),
        must: false,
        to: CardDest::Stay,
        reveal: true,
        shuffle: false,
        optional: false,
        share_land_type: false,
        selection: None,
        by: Picker::Owner,
        shown: card_model::HandShown::No,
        search_also: Vec::new(),
        from_all: false,
        gain_control: false,
    };
    assert!(holds_search_results(&Effect::Note(Box::new(search))));
}
