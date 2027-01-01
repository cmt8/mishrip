//! D-2729. CR 101.4a–b, 508.5, 701.9, 701.21, 400.7j and 111.6.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Trail Beetle";
const SCRIPT:&str="Name:Test Trail Beetle
ManaCost:3
Types:Creature Insect
PT:2/3
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Pair | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Pair:DB$ ChooseCard | Defined$ TriggeredDefendingPlayer & You | Mandatory$ True | Choices$ Card.inZoneHand,Permanent.CanBeSacrificedBy | ChoiceZone$ Hand,Battlefield | ControlledByPlayer$ Chooser | ChoiceTitle$ Text | AILogic$ WorstCard | SubAbility$ Throw
SVar:Throw:DB$ Discard | Mode$ TgtChoose | Defined$ TriggeredDefendingPlayer & You | DiscardValid$ Card.ChosenCard | SubAbility$ Give
SVar:Give:DB$ SacrificeAll | ValidCards$ Card.ChosenCardStrict | SubAbility$ Refill
SVar:Refill:DB$ Draw | NumCards$ N | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearChosenCard$ True
SVar:N:Count$ValidGraveyard Land.ChosenCard
K:Encore:2
Oracle:Text.";
const SAFE: &str = "Name:Test Closed Gate\nManaCost:1\nTypes:Artifact\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Lost Ground\nManaCost:2\nTypes:Artifact\nR:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Land | ReplaceWith$ Away | Description$ Text.\nSVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const WALKER: &str = "Name:Test Trail Sage\nManaCost:4\nTypes:Legendary Planeswalker Toy\nLoyalty:4\nA:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Smudge\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(SCRIPT), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCRIPT, SAFE, EXILE, WALKER, KILL], &[]),
        2729,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc
}
fn attack(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    assert_eq!(s.st.stack.len(), 1);
    s
}
fn choose(s: &mut Script, p: PlayerId, id: ObjectId) {
    assert_eq!((s.who(), s.kind()), (p, ChoiceKind::DiscardOrSacrifice));
    s.pick("discard or sacrifice", |_, o| {
        *o == OptionDesc::Card { card: id }
    });
}
fn draws(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Drew { player: A, .. }))
}
#[test]
fn both_players_act_together_after_a_private_discard_or_public_permanent_choice() {
    for discard in [false, true] {
        let mut sc = scene();
        let card = sc.card(A, Hand, "Island");
        let land = sc.card(A, Battlefield, "Mountain");
        let theirs = sc.card(B, Hand, "Plains");
        let other = sc.card(B, Battlefield, "Swamp");
        let mut s = attack(sc);
        s.pass_all();
        choose(&mut s, A, if discard { card } else { land });
        assert_eq!(s.st.object(card).zone, Hand);
        assert_eq!(s.st.object(land).zone, Battlefield);
        for p in [B, C] {
            assert_eq!(
                player_view(&s.st, p).public_choices,
                vec![(A, if discard { vec![] } else { vec![land] })]
            );
        }
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        choose(&mut s, B, if discard { other } else { theirs });
        assert_eq!(draws(&s), 2);
        assert!(
            s.find(A, Graveyard, if discard { "Island" } else { "Mountain" })
                .is_some()
        );
        assert!(
            s.find(B, Graveyard, if discard { "Swamp" } else { "Plains" })
                .is_some()
        );
    }
}
#[test]
fn exclude_land_tokens_and_sacrifices_replaced_with_exile() {
    for token in [false, true] {
        let mut sc = scene();
        let land = sc.card(A, Battlefield, "Swamp");
        if token {
            sc.st.objects.get_mut(&land).unwrap().is_token = true;
        } else {
            sc.card(C, Battlefield, "Test Lost Ground");
        }
        let safe = sc.card(B, Battlefield, "Test Closed Gate");
        let card = sc.card(B, Hand, "Mountain");
        let mut s = attack(sc);
        s.pass_all();
        choose(&mut s, A, land);
        assert_eq!(s.options(), &[OptionDesc::Card { card }]);
        choose(&mut s, B, card);
        assert_eq!(draws(&s), 1);
        assert!(s.st.objects.contains_key(&safe));
        assert_eq!(s.find(A, Exile, "Swamp").is_some(), !token);
        assert_eq!(
            s.count(|e| matches!(e, Event::Sacrificed { player: A, .. })),
            1
        );
    }
}
#[test]
fn the_planeswalkers_controller_must_act_even_when_both_hands_are_empty() {
    let mut sc = scene();
    let walker = sc.card(C, Battlefield, "Test Trail Sage");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    sc.card(B, Battlefield, "Swamp");
    let mut s = Script::new(sc.build());
    let source = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ").to_lowercase();
    assert!(
        text.contains("defending player") && text.contains("land cards") && text.contains("encore"),
        "{text}"
    );
    s.pass_all().pick("attack planeswalker",|_,o|matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==walker)).pass_all();
    choose(&mut s, A, source);
    choose(&mut s, C, walker);
    assert_eq!(draws(&s), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
    assert!(s.find(B, Battlefield, "Swamp").is_some());
}
#[test]
fn a_missing_source_and_an_impossible_choice_do_not_skip_the_defender() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Smudge");
    let land = sc.card(B, Battlefield, "Plains");
    let mut s = attack(sc);
    s.pass()
        .cast("Test Smudge")
        .target(NAME)
        .pay()
        .pass_all()
        .pass_all();
    choose(&mut s, B, land);
    assert_eq!(draws(&s), 1);
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn reject_optional_or_unlinked_actions() {
    for (a, b) in [
        ("Mandatory$ True", "Mandatory$ False"),
        ("ControlledByPlayer$ Chooser", "ControlledByPlayer$ You"),
        ("Land.ChosenCard", "Land"),
        ("Card.ChosenCardStrict", "Card"),
        ("TriggeredDefendingPlayer & You", "TriggeredDefendingPlayer"),
        ("ValidCard$ Card.Self", "ValidCard$ Creature.YouCtrl"),
        ("ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        assert!(
            !forge_test_blockers(&SCRIPT.replace(a, b)).is_empty(),
            "{a}"
        );
    }
}
#[test]
fn one_graveyard_order_covers_the_discard_and_the_stolen_land() {
    let mut sc = scene();
    let card = sc.card(A, Hand, "Swamp");
    let land = sc.card(A, Battlefield, "Island");
    sc.st.objects.get_mut(&land).unwrap().controller = B;
    let mut s = attack(sc);
    s.pass_all();
    assert!(!s.options().contains(&OptionDesc::Card { card: land }));
    choose(&mut s, A, card);
    choose(&mut s, B, land);
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::OrderGraveyard));
    assert_eq!(draws(&s), 0);
    s.keep_graveyard_order();
    assert_eq!(draws(&s), 2);
    assert!(s.find(A, Graveyard, "Island").is_some());
}
