//! D-332. See docs/rules-notes/d332-search-zones.md.
use card_model::{CardZone, Keyword};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Small Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const GIANT: &str = "Name:Test Hill Walker\nManaCost:7\nTypes:Creature Giant\nPT:6/6\nOracle:";
const FIND: &str = "Name:Test Trail\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | Origin$ Library | OriginAlternative$ Graveyard | Destination$ Hand | ChangeType$ Creature.YouOwn+cmcLE2 | SpellDescription$ Text.\n\
Oracle:Search your library and/or graveyard for a creature card with mana value 2 or less, reveal it, and put it into your hand. If you search your library this way, shuffle.";
const RALLY: &str = "Name:Test Trail\nManaCost:X G\nTypes:Sorcery\n\
A:SP$ ChangeZone | Origin$ Library | OriginAlternative$ Graveyard | Hidden$ True | Destination$ Battlefield | ChangeType$ Creature.YouCtrl+cmcLEX | ShuffleNonMandatory$ True | SubAbility$ Rally | SpellDescription$ Text.\n\
SVar:Rally:DB$ PumpAll | ValidCards$ Creature.YouCtrl | NumAtt$ +X | NumDef$ +X | KW$ Haste | ConditionCheckSVar$ X | ConditionSVarCompare$ GE10\n\
SVar:X:Count$xPaid\nOracle:Search your library and/or graveyard for a creature card with mana value X or less and put it onto the battlefield. If you search your library this way, shuffle. If X is 10 or more, creatures you control get +X/+X and gain haste until end of turn.";

fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[spell, FOX, GIANT], &[]),
        332,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Island", 5);
    sc.library(B, "Forest", 5);
    sc.card(A, Zone::Hand, "Test Trail");
    sc.card(B, Zone::Graveyard, "Test Small Fox");
    sc
}

#[test]
fn graveyard_only_uses_a_public_match_without_looking_or_shuffling() {
    let mut sc = scene(FIND);
    sc.card(A, Zone::Graveyard, "Test Small Fox");
    sc.card(A, Zone::Graveyard, "Test Hill Walker");
    sc.card(A, Zone::Library, "Test Small Fox");
    let mut s = Script::new(sc.build());
    let order = s.st.zones.libraries[0].clone();
    s.cast("Test Trail").pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchZones);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 2 });
    assert_eq!(
        s.options(),
        &[
            OptionDesc::SearchZone {
                zone: CardZone::Library
            },
            OptionDesc::SearchZone {
                zone: CardZone::Graveyard
            }
        ]
    );
    assert!(player_view(&s.st, A).revealed.is_empty());
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.st.zones.libraries[0], order);
    assert!(s.find(A, Zone::Hand, "Test Small Fox").is_some());
    assert!(s.find(A, Zone::Graveyard, "Test Hill Walker").is_some());
    assert!(s.find(B, Zone::Graveyard, "Test Small Fox").is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { .. } | Event::Shuffled { .. })),
        0
    );
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 1);
}

#[test]
fn both_zones_share_one_choice_and_only_the_searcher_sees_the_library() {
    for from_grave in [false, true] {
        let mut sc = scene(FIND);
        let grave = sc.card(A, Zone::Graveyard, "Test Small Fox");
        let library = sc.card(A, Zone::Library, "Test Small Fox");
        sc.card(A, Zone::Library, "Test Hill Walker");
        let mut s = Script::new(sc.build());
        s.cast("Test Trail")
            .pass_all()
            .respond(Response::Pick(vec![0, 1]));
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        assert_eq!(s.options().len(), 2);
        assert_eq!(player_view(&s.st, A).revealed.len(), 7);
        assert!(player_view(&s.st, B).revealed.is_empty());
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        let selected = if from_grave { grave } else { library };
        s.pick(
            "one match",
            |_, o| matches!(o, OptionDesc::Card{card} if *card == selected),
        );
        assert!(s.find(A, Zone::Hand, "Test Small Fox").is_some());
        assert_eq!(
            s.find(A, Zone::Graveyard, "Test Small Fox").is_none(),
            from_grave
        );
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert!(player_view(&s.st, A).revealed.is_empty());
    }
}

#[test]
fn only_a_matching_card_in_a_selected_public_zone_makes_finding_mandatory() {
    for both in [false, true] {
        let mut sc = scene(FIND);
        sc.card(
            A,
            Zone::Graveyard,
            if both {
                "Test Hill Walker"
            } else {
                "Test Small Fox"
            },
        );
        sc.card(A, Zone::Library, "Test Small Fox");
        let mut s = Script::new(sc.build());
        s.cast("Test Trail")
            .pass_all()
            .respond(Response::Pick(if both { vec![0, 1] } else { vec![0] }));
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        s.respond(Response::Pick(vec![]));
        assert!(s.st.zones.hands[0].is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    }
}

#[test]
fn announced_x_limits_both_zones_and_the_following_effect_includes_the_found_creature() {
    for (x, find) in [(2, true), (10, true), (10, false)] {
        let mut sc = scene(RALLY);
        sc.cards(A, Zone::Battlefield, &["Forest"; 11]);
        let prior = sc.card(A, Zone::Battlefield, "Test Hill Walker");
        let library = sc.card(A, Zone::Library, "Test Small Fox");
        sc.card(A, Zone::Graveyard, "Test Hill Walker");
        let mut s = Script::new(sc.build());
        s.cast("Test Trail")
            .x(x)
            .pay()
            .pass_all()
            .respond(Response::Pick(if find { vec![0, 1] } else { vec![0] }));
        assert_eq!(s.options().len(), if x == 10 && find { 2 } else { 1 });
        if find {
            s.pick(
                "library",
                |_, o| matches!(o, OptionDesc::Card{card} if *card == library),
            );
            let now = s.find(A, Zone::Battlefield, "Test Small Fox").unwrap();
            assert_eq!(chars(&s.st, now).power, Some(if x == 10 { 11 } else { 1 }));
            assert_eq!(chars(&s.st, now).has(Keyword::Haste), x == 10);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(
            chars(&s.st, prior).power,
            Some(if x == 10 { 16 } else { 6 })
        );
    }
}

#[test]
fn unsupported_origins_and_multiple_or_unqualified_cards_stay_blocked() {
    for bad in [
        FIND.replace(
            "OriginAlternative$ Graveyard",
            "OriginAlternative$ Graveyard,Sideboard",
        ),
        FIND.replace(
            "OriginAlternative$ Graveyard",
            "OriginAlternative$ Graveyard | ChangeNum$ 2",
        ),
        FIND.replace(
            "OriginAlternative$ Graveyard",
            "OriginAlternative$ Graveyard | NoShuffle$ True",
        ),
        FIND.replace("Creature.YouOwn+cmcLE2", "Card"),
        FIND.replace("Creature.YouOwn+cmcLE2", "Card.YouOwn"),
        FIND.replace("Origin$ Library", "Origin$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
