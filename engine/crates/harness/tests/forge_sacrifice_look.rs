//! D-709. See docs/rules-notes/d709-sacrifice-look.md.
mod knowledge;
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RITE: &str = "Name:Test Rite of Spring\nManaCost:1 G\nTypes:Enchantment\n\
T:Mode$ Phase | TriggerZones$ Battlefield | Phase$ End of Turn | ValidPlayer$ You | IsPresent$ Creature.YouCtrl | Execute$ Look | TriggerDescription$ Text.\n\
SVar:Look:DB$ PeekAndReveal | Defined$ You | NoReveal$ True | PeekAmount$ 3 | SubAbility$ Pay\n\
SVar:Pay:DB$ Sacrifice | SacValid$ Creature | Optional$ True | RememberSacrificed$ True | SubAbility$ Swap\n\
SVar:Swap:DB$ Dig | DigNum$ 3 | ConditionDefined$ Remembered | ConditionPresent$ Card | ChangeValid$ Creature.cmcLEN | ChangeNum$ 1 | SubAbility$ None | Optional$ True | DestinationZone$ Battlefield | RestRandomOrder$ True\n\
SVar:None:DB$ Dig | DigNum$ 3 | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0 | ChangeValid$ Card.cmcLEN | ChangeNum$ 0 | SubAbility$ Forget | Optional$ True | DestinationZone$ Library | RestRandomOrder$ True\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nSVar:N:Remembered$CardManaCost/Plus.1\nOracle:At the beginning of your end step, if you control a creature, look at the top three cards of your library.";
const FOX: &str = "Name:Test Small Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/2\nOracle:";
const BEAR: &str = "Name:Test Large Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nOracle:";
const ELK: &str = "Name:Test Larger Elk\nManaCost:2 G\nTypes:Creature Elk\nPT:3/3\nOracle:";
const KILL: &str = "Name:Test Sudden Downfall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const EXILE: &str = "Name:Test Icy Gate\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Away | Description$ Text.\n\
SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RITE, FOX, BEAR, ELK, KILL, EXILE], &[]),
        709,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.library(B, "Forest", 4);
    sc.card(B, Battlefield, "Test Small Fox");
    sc.card(A, Battlefield, "Test Rite of Spring");
    sc
}

#[test]
fn cr_608_2h_the_private_look_precedes_sacrifice_and_replaced_death_still_counts() {
    for exile in [false, true] {
        let mut sc = scene();
        if exile {
            sc.card(B, Battlefield, "Test Icy Gate");
        }
        let fox = sc.card(A, Battlefield, "Test Small Fox");
        let outside = sc.card(A, Library, "Test Large Bear");
        let bear = sc.card(A, Library, "Test Large Bear");
        sc.card(A, Library, "Test Sudden Downfall");
        sc.card(A, Library, "Test Larger Elk");
        let start = sc.build();
        let mut s = Script::new(start.clone());
        let src = s.find(A, Battlefield, "Test Rite of Spring").unwrap();
        let words = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            words.contains("if you control a creature")
                && words.contains("top three cards")
                && words.contains("1 plus"),
            "{words}"
        );
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
        assert_eq!(player_view(&s.st, A).revealed.len(), 3);
        assert!(player_view(&s.st, B).revealed.is_empty());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0]));
            assert!(
                g.find(A, if exile { Exile } else { Graveyard }, "Test Small Fox")
                    .is_some()
            );
            assert_eq!(g.kind(), ChoiceKind::ChooseCards);
            assert_eq!(g.options(), [OptionDesc::Card { card: bear }]);
            assert_eq!(player_view(&g.st, A).revealed.len(), 3);
            assert!(player_view(&g.st, B).revealed.is_empty());
            g.respond(Response::Pick(vec![0]));
            assert!(g.find(A, Battlefield, "Test Large Bear").is_some());
            assert_eq!(g.st.zones.list(Library, A).last(), Some(&outside));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        let mut client = EventView::new(&start, Seat::Player(B));
        let mut model = knowledge::Model::new(&start, Seat::Player(B));
        for e in &s.events {
            let seen = client.redact(std::slice::from_ref(e));
            model.check(e, &seen);
        }
        model.check_view(&s.st, &player_view(&s.st, B));
    }
}

#[test]
fn cr_608_2c_either_optional_action_may_be_skipped_but_the_rest_still_go_to_bottom() {
    for pay in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Small Fox");
        let keep = sc.card(A, Library, "Forest");
        for _ in 0..3 {
            sc.card(A, Library, "Test Large Bear");
        }
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        if pay {
            s.respond(Response::Pick(vec![0]));
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        }
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.find(A, Graveyard, "Test Small Fox").is_some(), pay);
        assert!(s.find(A, Battlefield, "Test Large Bear").is_none());
        assert_eq!(s.st.zones.list(Library, A).last(), Some(&keep));
    }
}

#[test]
fn cr_603_4_condition_checked_twice_but_an_empty_library_alone_does_not_stop_the_sacrifice() {
    for present in [true, false] {
        let mut sc = scene();
        if present {
            sc.card(A, Battlefield, "Test Small Fox");
        }
        sc.card(A, Hand, "Test Sudden Downfall");
        sc.library(A, "Forest", 4);
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.stack.len(), usize::from(present));
        if present {
            let fox = s.find(A, Battlefield, "Test Small Fox").unwrap();
            s.cast("Test Sudden Downfall")
                .target_object(fox)
                .pay()
                .pass_all()
                .pass_all();
        }
        assert_eq!(s.count(|e| matches!(e, Event::LookedAtLibrary { .. })), 0);
    }
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Small Fox");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all().respond(Response::Pick(vec![0]));
    assert!(s.find(A, Graveyard, "Test Small Fox").is_some());
}

#[test]
fn reject_different_limits_and_nonmatching_branches() {
    for bad in [
        RITE.replace("Plus.1", "Plus.2"),
        RITE.replacen("DigNum$ 3", "DigNum$ 1", 1),
        RITE.replace("ConditionCompare$ EQ0", "ConditionCompare$ GT0"),
        RITE.replace("Creature.cmcLEN", "Creature.cmcLTN"),
        RITE.replace("SacValid$ Creature", "SacValid$ Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
