//! D-873. Search permissions on a single face-down exile object.
mod knowledge;
use card_model::{CardDefId, FaceDown};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, HIDDEN, Seat},
    mana::ManaType::Green,
    objects::SpecialExile,
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEARCH: &str = "Name:Test Borrowed Index\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ ChangeZone | Origin$ Library | Destination$ Exile | ValidTgts$ Opponent | ChangeType$ Card | ChangeNum$ 1 | ExileFaceDown$ True | RememberChanged$ True | SubAbility$ Lend\n";
const VISITOR: &str = "Name:Test Amber Visitor\nManaCost:0\nTypes:Creature Owl\nPT:1/1\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Browse\n\
    SVar:Browse:DB$ ChangeZone | Origin$ Library | Destination$ Exile | Mandatory$ True | ChangeType$ Card | ChangeNum$ 1 | ExileFaceDown$ True | RememberChanged$ True | SubAbility$ Lend\n\
    S:Mode$ Continuous | Affected$ Card.YouCtrl+wasCastFromExile | AffectedZone$ Stack | AddKeyword$ Convoke\n";
const LEND: &str = "SVar:Lend:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Read | Duration$ Permanent | ForgetOnMoved$ Exile | SubAbility$ Clear\n\
    SVar:Read:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | MayLookAt$ You\n\
    SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const FEE: &str = "Name:Test Avocado Seed\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const MODAL: &str = "Name:Test Ebony Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/3\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Cedar Trail\nManaCost:no cost\nTypes:Land\nOracle:";
const MOTH: &str =
    "Name:Test Green Moth\nManaCost:G\nTypes:Creature Insect\nPT:1/1\nK:Morph:0\nOracle:Text.";
const RETURN: &str = "Name:Test Wing Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                &format!("{SEARCH}{LEND}"),
                &format!("{VISITOR}{LEND}"),
                FEE,
                MODAL,
                MOTH,
                RETURN,
            ],
            &[],
        ),
        873,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Borrowed Index");
    sc
}
fn pick(s: &mut Script, id: ObjectId) -> ObjectId {
    s.pick("one page", |_, o| *o == OptionDesc::Card { card: id });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let result = s.st.zones.exile[0];
    assert_eq!(s.st.object(result).face_down, Some(FaceDown::Exiled));
    assert_eq!(
        s.st.object(result).special_exile,
        Some(SpecialExile::PrivatePlay {
            player: A,
            permission: Default::default()
        })
    );
    result
}
fn borrow(s: &mut Script, id: ObjectId) -> ObjectId {
    s.cast("Test Borrowed Index").target_player(B).pass_all();
    assert_eq!(
        (s.who(), s.kind()),
        (
            A,
            ChoiceKind::ChooseFrom {
                owner: B,
                zone: Library
            }
        )
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert!(player_view(&s.st, B).revealed.is_empty());
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    pick(s, id)
}

#[test]
fn cr_406_3_the_searcher_alone_can_keep_looking() {
    let mut previous = None;
    for name in ["Test Avocado Seed", "Test Green Moth"] {
        let mut sc = scene();
        let id = sc.card(B, Library, name);
        let start = sc.build();
        let def = start.object(id).card;
        let mut s = Script::new(start.clone());
        let found = borrow(&mut s, id);
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::SearchedLibraryOf {
                    player: A,
                    owner: B
                }
            )),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { player: A } | Event::Revealed { .. })),
            0
        );
        assert_eq!(player_view(&s.st, A).exile[0].underneath, Some(def));
        let mut reports = Vec::new();
        for seat in [Seat::Player(B), Seat::Spectator] {
            let mut redactor = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut events = Vec::new();
            for e in &s.events {
                let sent = redactor.redact(std::slice::from_ref(e));
                model.check(e, &sent);
                events.extend(sent);
            }
            let view = seat_view(&s.st, seat);
            model.check_view(&s.st, &view);
            assert_eq!(view.exile[0].underneath, None);
            assert_eq!(view.exile[0].card, CardDefId::FORETOLD);
            assert!(events.iter().any(|e| matches!(e,Event::MovedUnseen{old:HIDDEN,new,from:Library,to:Exile,..} if *new==found)));
            reports.push((events, view));
        }
        if let Some(last) = previous {
            assert_eq!(last, reports);
        }
        previous = Some(reports);
    }
}

#[test]
fn cr_601_2_payment_requires_the_printed_color_and_casting_reveals_once() {
    for land in ["Forest", "Island"] {
        let mut sc = scene();
        sc.card(A, Battlefield, land);
        sc.card(B, Battlefield, "Forest");
        let id = sc.card(B, Library, "Test Avocado Seed");
        let mut s = Script::new(sc.build());
        let found = borrow(&mut s, id);
        assert_eq!(
            s.has(|_, o| *o == OptionDesc::CastSpell { card: found }),
            land == "Forest"
        );
        if land == "Island" {
            s.pass();
            assert_eq!(s.who(), B);
            assert!(!s.has(|_, o| *o == OptionDesc::CastSpell { card: found }));
            continue;
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick("exiled seed", |_, o| {
                *o == OptionDesc::CastSpell { card: found }
            })
            .pay();
            assert_eq!(
                g.count(|e| matches!(e, Event::Revealed{player:A,cards} if cards==&[found])),
                1
            );
            assert_eq!(g.st.stack[0].controller, A);
            g.pass_all();
            assert_eq!(g.st.player(A).life, 23);
            let used = g.find(B, Graveyard, "Test Avocado Seed").unwrap();
            assert_eq!(g.st.object(used).special_exile, None);
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}

#[test]
fn cr_712_9_only_the_available_land_play_can_be_spent_on_the_back() {
    for spent in [false, true] {
        let mut sc = scene();
        let id = sc.card(B, Library, "Test Ebony Fox");
        let land = sc.card(A, Hand, "Forest");
        let mut s = Script::new(sc.build());
        if spent {
            s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: land });
        }
        let found = borrow(&mut s, id);
        assert!(s.has(|_, o| *o == OptionDesc::CastSpell { card: found }));
        assert_eq!(
            s.has(|_, o| *o
                == OptionDesc::PlayLandFace {
                    card: found,
                    face: 1
                }),
            !spent
        );
        if spent {
            s.pick("front", |_, o| *o == OptionDesc::CastSpell { card: found })
                .pass_all();
        } else {
            s.play_face("Test Cedar Trail");
            assert!(!s.has(|_, o| *o == OptionDesc::PlayLand { card: land }));
        }
        let permanent = *s.st.zones.battlefield.last().unwrap();
        let o = s.st.object(permanent);
        assert_eq!((o.owner, o.controller, o.face), (B, A, u8::from(!spent)));
        assert!(o.face_down.is_none() && o.special_exile.is_none());
    }
}

#[test]
fn cr_708_4_a_face_down_cast_stays_unknown_to_the_owner() {
    let mut sc = scene();
    let id = sc.card(B, Library, "Test Green Moth");
    sc.cards(A, Battlefield, &["Island"; 3]);
    let mut s = Script::new(sc.build());
    let found = borrow(&mut s, id);
    s.pick(
        "morph",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card,..} if *card==found),
    )
    .pay();
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    assert!(player_view(&s.st, B).stack[0].underneath.is_none());
    s.pass_all();
    let v = player_view(&s.st, B);
    assert!(v.battlefield.last().unwrap().underneath.is_none());
}

#[test]
fn cr_702_51_own_search_keeps_the_play_permission_but_only_a_live_source_grants_convoke() {
    for leave in [false, true] {
        let mut sc = scene();
        sc.cards(
            A,
            Hand,
            &[
                "Test Amber Visitor",
                "Test Wing Retreat",
                "Test Avocado Seed",
            ],
        );
        let moth = sc.card(A, Battlefield, "Test Green Moth");
        let id = sc.card(A, Library, "Test Avocado Seed");
        let mut s = Script::new(sc.build());
        s.cast("Test Amber Visitor").pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        let found = pick(&mut s, id);
        assert_eq!(s.options().iter().filter(|o|matches!(o,OptionDesc::CastSpell{card} if s.face_name(*card,0)=="Test Avocado Seed")).count(),1);
        if leave {
            s.cast("Test Wing Retreat")
                .target("Test Amber Visitor")
                .pass_all();
            assert!(!s.has(|_, o| *o == OptionDesc::CastSpell { card: found }));
            assert_eq!(
                s.st.object(found).special_exile,
                Some(SpecialExile::PrivatePlay {
                    player: A,
                    permission: Default::default()
                })
            );
            assert!(player_view(&s.st, A).exile[0].underneath.is_some());
        } else {
            s.pick("exiled seed", |_, o| {
                *o == OptionDesc::CastSpell { card: found }
            })
            .pick("convoke", |_, o| {
                *o == OptionDesc::TapToPay {
                    source: moth,
                    mana: Some(Green),
                }
            })
            .pass_all();
            assert!(s.st.object(moth).tapped);
            assert_eq!(s.st.player(A).life, 23);
        }
    }
}

#[test]
fn incomplete_or_broader_search_permissions_are_blocked() {
    for bad in [
        SEARCH.replace("Opponent", "Player") + LEND,
        SEARCH.replace("ChangeNum$ 1", "ChangeNum$ 2") + LEND,
        SEARCH.replace("ExileFaceDown$ True", "ExileFaceDown$ False") + LEND,
        VISITOR.replace("Mandatory$ True", "Mandatory$ False") + LEND,
        format!(
            "{SEARCH}{}",
            LEND.replace("MayLookAt$ You", "MayLookAt$ Player")
        ),
        format!(
            "{SEARCH}{}",
            LEND.replace("MayPlay$ True", "MayPlay$ True | MayPlayIgnoreColor$ True")
        ),
        format!(
            "{VISITOR}{}",
            LEND.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Hand")
        ),
        format!(
            "{SEARCH}{}",
            LEND.replace("Duration$ Permanent", "Duration$ UntilEndOfTurn")
        ),
        format!(
            "{SEARCH}{}",
            LEND.replace("ClearRemembered$ True", "ClearRemembered$ False")
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_118_9_a_printed_alternative_cost_stays_available() {
    let alt = "Name:Test Lavender Bud\nManaCost:7 R\nTypes:Instant\n\
      A:SP$ GainLife | LifeAmount$ 1\n\
      S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[alt, &format!("{SEARCH}{LEND}")], &[]),
        873,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Borrowed Index");
    sc.library(B, "Forest", 6);
    let id = sc.card(B, Library, "Test Lavender Bud");
    let mut s = Script::new(sc.build());
    let found = borrow(&mut s, id);
    assert!(!s.has(|_, o| *o == OptionDesc::CastSpell { card: found }));
    s.cast_with("Test Lavender Bud").pass_all();
    assert_eq!(s.st.player(A).life, 21);
}

#[test]
fn cr_400_7j_a_replacement_grants_its_own_play_permission_only() {
    let guide = "Name:Test Night Guide\nManaCost:1 B\nTypes:Creature Human\nPT:1/3\n\
      S:Mode$ Continuous | Affected$ Opponent | ControlOpponentsSearchingLibrary$ You\n\
      R:Event$ Moved | ValidCard$ Card.OppOwn | FoundSearchingLibrary$ True | Origin$ Library | ReplaceWith$ Divert | ActiveZones$ Battlefield\n\
      SVar:Divert:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | SubAbility$ Lend\n\
      SVar:Lend:DB$ Effect | Duration$ Permanent | StaticAbilities$ Permit | RememberObjects$ ReplacedCard | ForgetOnMoved$ Exile\n\
      SVar:Permit:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlayIgnoreColor$ True\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[guide, &format!("{VISITOR}{LEND}")], &[]),
        873,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Amber Visitor");
    sc.card(B, Battlefield, "Test Night Guide");
    sc.library(A, "Forest", 6);
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Visitor").pass_all().pass_all();
    assert_eq!(
        (s.who(), s.kind()),
        (B, ChoiceKind::ControlledSearch { owner: A })
    );
    s.respond(Response::Pick(vec![0]));
    let found = s.st.zones.exile[0];
    let o = s.st.object(found);
    assert_eq!(
        o.special_exile,
        Some(SpecialExile::SearchGrant { player: B })
    );
    assert_eq!(o.face_down, None);
    assert!(!s.has(|_, o| *o == OptionDesc::PlayLand { card: found }));
}
