//! D-2142. See docs/rules-notes/d2142-exile-for-lands.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Forked Road";
const BIRD: &str = "Test Duck";
const SPELL:&str="Name:Test Forked Road
ManaCost:0
Types:Instant
A:SP$ Pump | ValidTgts$ Creature.OppCtrl,Artifact.OppCtrl | TargetMin$ 0 | TargetMax$ Each | TargetsForEachPlayer$ True | SubAbility$ Ask | SpellDescription$ Text.
SVar:Each:PlayerCountOpponents$Amount
SVar:Ask:DB$ RepeatEach | RepeatPlayers$ TargetedController | RepeatSubAbility$ Offer | SubAbility$ Depart
SVar:Offer:DB$ GenericChoice | Defined$ Remembered | ShowChoice$ ExceptSelf | Choices$ Out,Stay
SVar:Out:DB$ Pump | Defined$ Targeted.RememberedPlayerCtrl | RememberPumped$ True
SVar:Stay:DB$ StoreSVar | SVar$ Lands | Type$ CountSVar | Expression$ Lands/Plus.1
SVar:Lands:Number$0
SVar:Depart:DB$ ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ Card.IsRemembered | SubAbility$ Find
SVar:Find:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land | Tapped$ True | ChangeNum$ Lands | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Each opponent may exile the target creature or artifact they control. If one or more of the chosen permanents are still on the battlefield, find up to that many land cards and put them onto the battlefield tapped.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(
            &[
                SPELL,
                "Name:Test Duck\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:",
                "Name:Test Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nK:Shroud\nOracle:Shroud",
                "Name:Test Rack\nManaCost:1\nTypes:Artifact\nOracle:",
                "Name:Test Orchard\nManaCost:no cost\nTypes:Land\nOracle:",
                "Name:Test Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[],
        ),
        2142,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(A, Library, &[BIRD, "Forest", "Island", "Test Orchard"]);
    sc.card(A, Battlefield, BIRD);
    sc.card(B, Battlefield, "Test Owl");
    sc
}
fn offer(s: &Script, player: PlayerId, card: ObjectId) {
    assert_eq!(s.who(), player);
    assert_eq!(s.kind(), ChoiceKind::ChooseToExile);
    assert_eq!(s.options(), [OptionDesc::Card { card }]);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
}
fn shuffled(s: &Script, n: usize) {
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), n);
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
        n
    );
}
#[test]
fn cr_101_4_active_player_first_public_decisions_then_one_exile_batch() {
    let mut sc = setup();
    sc.turn(C, Step::PrecombatMain);
    let b = sc.card(B, Battlefield, BIRD);
    let c = sc.card(C, Battlefield, "Test Rack");
    let d = sc.card(D, Battlefield, BIRD);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("up to one target creature or artifact that player controls")
            && text.contains("up to that many land cards"),
        "{text}"
    );
    s.pass().pass().cast(NAME);
    assert_eq!(s.options().len(), 1);
    s.target_object(b)
        .target_object(c)
        .target_object(d)
        .pay()
        .pass_all();
    offer(&s, C, c);
    s.respond(Response::Pick(vec![0]));
    offer(&s, D, d);
    assert_eq!(player_view(&s.st, D).public_choices, [(C, vec![c])]);
    assert!(s.st.still_there(c));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.respond(Response::Pick(vec![]));
        offer(game, B, b);
        assert_eq!(
            player_view(&game.st, B).public_choices,
            [(C, vec![c]), (D, vec![])]
        );
        assert!(game.st.zones.exile.is_empty());
        game.respond(Response::Pick(vec![0]));
        assert_eq!(game.st.zones.exile.len(), 2);
        assert!(game.st.still_there(d));
        assert_eq!(game.who(), A);
        assert_eq!(game.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(game.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(game.options().len(), 3);
        assert!(player_view(&game.st, C).decision.is_none());
        game.respond(Response::Pick(vec![]));
        shuffled(game, 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn two_keepers_allow_two_tapped_lands_including_nonbasic() {
    let mut sc = setup();
    let b = sc.card(B, Battlefield, BIRD);
    let c = sc.card(C, Battlefield, BIRD);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .target_object(b)
        .target_object(c)
        .pay()
        .pass_all()
        .respond(Response::Pick(vec![]))
        .respond(Response::Pick(vec![]));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    let indexes = s
        .options()
        .iter()
        .enumerate()
        .filter_map(|(i, opt)| {
            matches!(opt,OptionDesc::Card{card} if s.name(*card)!="Island").then_some(i)
        })
        .collect();
    s.respond(Response::Pick(indexes));
    for name in ["Forest", "Test Orchard"] {
        assert!(s.st.object(s.find(A, Battlefield, name).unwrap()).tapped);
    }
    shuffled(&s, 1);
}
#[test]
fn cr_608_2b_changed_controller_skips_the_offer_and_contributes_nothing() {
    for other in [false, true] {
        let mut sc = setup();
        let b = sc.card(B, Battlefield, BIRD);
        let c = sc.card(C, Battlefield, BIRD);
        sc.card(C, Hand, "Test Borrow");
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(b);
        if other {
            s.target_object(c);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pay()
            .pass()
            .pass()
            .cast("Test Borrow")
            .target_object(b)
            .pay()
            .pass_all()
            .pass_all();
        if other {
            offer(&s, C, c);
            s.respond(Response::Pick(vec![0]));
            assert!(!s.st.still_there(c));
        }
        assert!(s.st.still_there(b));
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!other)
        );
        shuffled(&s, 0);
    }
}
#[test]
fn no_chosen_targets_avoids_even_the_shuffle() {
    let mut sc = setup();
    sc.card(C, Battlefield, BIRD);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .respond(Response::Pick(vec![]))
        .pay()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    shuffled(&s, 0);
}
#[test]
fn reject_different_limits_decisions_moves_and_searches() {
    for (from, to) in [
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("Creature.OppCtrl", "Creature"),
        ("ShowChoice$ ExceptSelf", "Secretly$ True"),
        ("Lands/Plus.1", "Lands/Plus.2"),
        ("Destination$ Exile", "Destination$ Hand"),
        ("Tapped$ True", "Tapped$ False"),
        ("still on the battlefield", "in exile"),
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
