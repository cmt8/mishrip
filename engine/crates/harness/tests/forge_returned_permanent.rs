//! D-760. See docs/rules-notes/d760-returned-permanent.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sun Pass";
const PASS: &str = "Name:Test Sun Pass\nManaCost:no cost\nTypes:Land Desert\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Back | TriggerDescription$ Text.\n\
 SVar:Back:DB$ ChangeZone | Origin$ Battlefield | Destination$ Hand | Hidden$ True | Mandatory$ True | ChangeType$ Land.YouCtrl | RememberLKI$ True | AILogic$ NeverBounceItself | SubAbility$ See\n\
 SVar:See:DB$ Surveil | Amount$ 1 | ConditionDefined$ RememberedLKI | ConditionPresent$ Desert.Other | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:When Test Sun Pass enters, return a land you control to its owner's hand. If another Desert was returned this way, surveil 1.";
const DUNE: &str = "Name:Test Pale Dune\nManaCost:no cost\nTypes:Land Desert\nOracle:";
const TIDE: &str = "Name:Test Sun Tide\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | Defined$ Targeted | ValidTgts$ Permanent.nonLand | RememberLKI$ True | SubAbility$ Read | SpellDescription$ Text.\n\
 SVar:Read:DB$ Draw | ConditionDefined$ RememberedLKI | ConditionPresent$ Card.YouCtrl | NumCards$ 1 | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Return target nonland permanent to its owner's hand. If you controlled that permanent, draw a card.";
const FOX: &str = "Name:Test Sun Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const TAKE: &str = "Name:Test Sun Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PASS, DUNE, TIDE, FOX, TAKE], &[]),
        760,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Library, "Mountain");
    sc
}
#[test]
fn a_different_desert_allows_surveil_but_returning_the_source_does_not() {
    for choice in [NAME, "Forest", "Test Pale Dune"] {
        let mut sc = scene();
        let play = sc.card(A, Hand, NAME);
        sc.cards(A, Battlefield, &["Forest", "Test Pale Dune"]);
        sc.card(B, Battlefield, "Test Pale Dune");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(play)).join(" ");
        assert!(
            text.to_lowercase()
                .contains("if another desert was returned this way"),
            "{text}"
        );
        s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: play })
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 3);
        let target = s.find(A, Battlefield, choice).unwrap();
        let start = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("return", |_, o| *o == OptionDesc::Card { card: target });
            assert!(g.find(A, Hand, choice).is_some());
            if choice == "Test Pale Dune" {
                assert_eq!(g.kind(), ChoiceKind::SurveilGraveyard);
                assert!(player_view(&g.st, B).decision.is_none());
                g.pick("grave", |_, _| true);
                assert!(g.find(A, Graveyard, "Mountain").is_some());
            } else {
                assert_eq!(g.kind(), ChoiceKind::Priority);
                assert!(g.find(A, Library, "Mountain").is_some());
            }
        }
        assert_eq!(&s.events[start..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_last_controller_can_differ_from_the_owner_who_receives_the_card() {
    for stolen in [false, true] {
        let mut sc = scene();
        let fox = sc.card(B, Battlefield, "Test Sun Fox");
        sc.cards(A, Hand, &["Test Sun Loan", "Test Sun Tide"]);
        let mut s = Script::new(sc.build());
        if stolen {
            s.cast("Test Sun Loan").target_object(fox).pass_all();
        }
        s.cast("Test Sun Tide").target_object(fox).pass_all();
        assert!(s.find(B, Hand, "Test Sun Fox").is_some());
        assert_eq!(s.find(A, Hand, "Mountain").is_some(), stolen);
        assert!(player_view(&s.st, A).revealed.is_empty());
    }
}
#[test]
fn a_non_matching_record_or_another_zone_stays_blocked() {
    for bad in [
        PASS.replace("Desert.Other", "Desert"),
        PASS.replace("Desert.Other", "Land.Other"),
        PASS.replace("RememberLKI$ True", "RememberChanged$ True"),
        TIDE.replace("Card.YouCtrl", "Card.OppCtrl"),
        TIDE.replace("Destination$ Hand", "Destination$ Exile"),
        TIDE.replace("you controlled", "you owned"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const BIRD: &str = "Name:Test Sun Finch\nManaCost:0\nTypes:Creature Bird\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Back | TriggerDescription$ Text.\n\
 SVar:Back:DB$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent.nonBird+nonLand+YouCtrl | TargetMin$ 0 | TargetMax$ 1 | RememberLKI$ True | SubAbility$ Grow\n\
 SVar:Grow:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ 1 | ConditionDefined$ RememberedLKI | ConditionPresent$ Card.Permanent | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:When this creature enters, return up to one target non-Bird, nonland permanent you control to its owner's hand. If a permanent was returned this way, put a +1/+1 counter on this creature.";
const LEADER: &str =
    "Name:Test Sun Guide\nManaCost:1\nTypes:Legendary Creature Fox\nPT:2/2\nOracle:";
const SMASH: &str = "Name:Test Sun Flare\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn finch(token: bool, leader: bool) -> (Script, engine_core::ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BIRD, LEADER, SMASH], &[]),
        1495,
    );
    for p in [A, B] {
        sc.library(p, "Plains", 4);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Plains");
    sc.card(B, Battlefield, "Test Sun Guide");
    let fox = if leader {
        sc.commander(A, Battlefield, "Test Sun Guide")
    } else {
        sc.card(A, Battlefield, "Test Sun Guide")
    };
    if token {
        sc.st.objects.get_mut(&fox).unwrap().is_token = true;
    }
    let source = sc.card(A, Hand, "Test Sun Finch");
    sc.card(A, Hand, "Test Sun Flare");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ").to_lowercase();
    assert!(
        text.contains("if a permanent was returned this way"),
        "{text}"
    );
    s.cast("Test Sun Finch").pay().pass_all();
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: engine_core::stack::Target::Object(fox)
        }]
    );
    (s, fox)
}
fn growth(s: &Script) -> u32 {
    s.st.object(s.find(A, Battlefield, "Test Sun Finch").unwrap())
        .counters_of(card_model::CounterKind::PlusOne)
}
#[test]
fn a_card_or_token_actually_returned_enables_the_counter() {
    for token in [true, false] {
        let (mut s, fox) = finch(token, false);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.target_object(fox).pass_all();
            assert_eq!(growth(g), 1);
            assert_eq!(g.find(A, Hand, "Test Sun Guide").is_some(), !token);
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn no_counter_for_an_empty_choice_an_illegal_target_or_a_replaced_return() {
    for case in 0..3 {
        let (mut s, fox) = finch(false, case == 2);
        match case {
            0 => {
                s.respond(engine_core::Response::Pick(vec![])).pass_all();
            }
            1 => {
                s.target_object(fox)
                    .cast("Test Sun Flare")
                    .target_object(fox)
                    .pay()
                    .pass_all()
                    .pass_all();
            }
            _ => {
                s.target_object(fox).pass_all();
                assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
                s.pick("move to command", |_, o| *o == OptionDesc::Accept);
                assert!(s.find(A, Command, "Test Sun Guide").is_some());
            }
        }
        assert_eq!(growth(&s), 0, "case {case}");
    }
}
#[test]
fn return_must_be_bound_to_a_battlefield_move() {
    for bad in [
        BIRD.replace("Card.Permanent", "Card.Land"),
        BIRD.replace("If a permanent was returned", "If a creature was returned"),
        BIRD.replace("Destination$ Hand", "Destination$ Graveyard"),
        BIRD.replace("RememberLKI$ True", "RememberChanged$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
