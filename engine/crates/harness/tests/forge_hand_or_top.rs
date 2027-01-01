//! D-684. See docs/rules-notes/d684-hand-or-top.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Oak Guide\nManaCost:2 G\nTypes:Creature Elf\nPT:2/3\n\
 S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.\n\
 A:AB$ ChooseCard | Mandatory$ True | Cost$ G T tapXType<2/Creature> | ChoiceZone$ Hand,Library | PlayerTurn$ True | Reveal$ True | Choices$ Card.TopLibrary+YouOwn,Card.YouOwn+inZoneHand | SubAbility$ Put | ChoiceTitle$ Select one | SpellDescription$ Text.\n\
 SVar:Put:DB$ ChangeZone | Defined$ ChosenCard | Origin$ Library,Hand | ConditionDefined$ ChosenCard | ConditionPresent$ Creature | Destination$ Battlefield | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearChosenCard$ True\n\
 Oracle:You may look at the top card of your library any time.\\n{G}, {T}, Tap two untapped creatures you control: Reveal a card from your hand or the top card of your library. If you reveal a creature card this way, put it onto the battlefield. Activate only during your turn.";
const BIRD: &str = "Name:Test Oak Owl\nManaCost:U\nTypes:Creature Bird\nPT:2/1\nOracle:";
const FOX: &str =
    "Name:Test Oak Fox\nManaCost:W\nTypes:Creature Fox\nPT:1/2\nK:etbCounter:P1P1:1\nOracle:Text.";
const FALL: &str = "Name:Test Oak Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, BIRD, FOX, FALL], &[]),
        684,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 5);
    sc.cards(
        A,
        Battlefield,
        &["Forest", "Test Oak Guide", "Test Oak Owl", "Test Oak Owl"],
    );
    sc
}
fn activate(s: &mut Script) {
    s.activate("Test Oak Guide").pay();
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    s.respond(Response::Pick(vec![0, 1]));
    assert!(
        s.st.object(s.find(A, Battlefield, "Test Oak Guide").unwrap())
            .tapped
    );
}
#[test]
fn the_choice_is_private_the_reveal_is_public_and_entry_is_replaceable() {
    for library in [true, false] {
        let mut sc = scene();
        let top = sc.card(A, Library, "Test Oak Fox");
        let hand = sc.card(A, Hand, "Test Oak Fox");
        let mut s = Script::new(sc.build());
        activate(&mut s);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::RevealHandOrTop);
        assert_eq!(
            s.options(),
            [
                OptionDesc::Card { card: hand },
                OptionDesc::RevealLibraryTop
            ]
        );
        assert!(player_view(&s.st, B).decision.is_none());
        assert!(player_view(&s.st, B).players[0].library_top.is_none());
        assert_eq!(
            player_view(&s.st, A).players[0]
                .library_top
                .as_ref()
                .unwrap()
                .id,
            top
        );
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.respond(Response::Pick(vec![usize::from(library)]));
            let chosen = if library { top } else { hand };
            assert_eq!(
                g.count(
                    |e| matches!(e,Event::Revealed{player,cards} if *player==A && cards==&[chosen])
                ),
                1
            );
            let id = g.find(A, Battlefield, "Test Oak Fox").unwrap();
            assert_eq!(
                g.st.object(id)
                    .counters_of(card_model::CounterKind::PlusOne),
                1
            );
            assert_eq!(
                g.find(A, if library { Hand } else { Library }, "Test Oak Fox"),
                Some(if library { hand } else { top })
            );
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn losing_permission_before_resolution_keeps_the_top_blind() {
    let mut sc = scene();
    let top = sc.card(A, Library, "Island");
    sc.cards(A, Hand, &["Test Oak Fall", "Test Oak Fox"]);
    let mut s = Script::new(sc.build());
    activate(&mut s);
    s.cast("Test Oak Fall")
        .target("Test Oak Guide")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::RevealHandOrTop);
    for player in [A, B] {
        let v = player_view(&s.st, player);
        assert!(v.players[0].library_top.is_none());
        assert!(!v.revealed.iter().any(|o| o.id == top));
    }
    s.pick("blind top", |_, o| *o == OptionDesc::RevealLibraryTop);
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{cards,..} if cards==&[top])),
        1
    );
    assert_eq!(s.find(A, Library, "Island"), Some(top));
    assert!(s.find(A, Hand, "Test Oak Fox").is_some());
}
#[test]
fn absent_cards_are_not_options_and_hand_noncreatures_stay_put() {
    for hand in [true, false] {
        let mut sc = scene();
        if hand {
            sc.card(A, Hand, "Island");
        }
        let mut s = Script::new(sc.build());
        activate(&mut s);
        s.pass_all();
        if hand {
            assert_eq!(s.options().len(), 1);
            s.respond(Response::Pick(vec![0]));
            assert!(s.find(A, Hand, "Island").is_some());
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. })),
            usize::from(hand)
        );
    }
}
#[test]
fn cannot_activate_on_another_players_turn() {
    let mut sc = scene();
    sc.turn(B, Step::PrecombatMain);
    sc.card(A, Hand, "Test Oak Fox");
    let mut s = Script::new(sc.build());
    s.pass();
    assert_eq!(s.who(), A);
    assert!(!s.has(|s,o|matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)=="Test Oak Guide")));
}
#[test]
fn reveal_only_the_supported_choice_and_move() {
    for script in [
        GUIDE.replace("Reveal$ True", "Reveal$ False"),
        GUIDE.replace("ConditionPresent$ Creature", "ConditionPresent$ Land"),
        GUIDE.replace("Mandatory$ True", "Mandatory$ False"),
        GUIDE.replace("TopLibrary+", "TopLibrary+nonLand+"),
        GUIDE.replace(
            "ClearChosenCard$ True",
            "ClearChosenCard$ True | ClearRemembered$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&script).is_empty());
    }
}
