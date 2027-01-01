//! D-549. See docs/rules-notes/d549-counted-annihilator.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Swallower";
const BODY: &str = "Name:Test Swallower
ManaCost:0
Types:Creature Wurm
PT:2/2
K:etbCounter:P1P1:Y:no Condition:Text.
SVar:Y:Count$ValidExile Card$GreatestCardManaCost
S:Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Annihilator:X | Description$ Text.
SVar:X:Count$CardCounters.P1P1
Oracle:Text.";
const BIG: &str = "Name:Test Big Bird\nManaCost:7\nTypes:Creature Bird\nPT:1/1\nK:Foretell:U\nOracle:Foretell {U}";
const TWO: &str = "Name:Test Small Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/1\nOracle:";
const FOUR: &str = "Name:Test Large Fox\nManaCost:X 4\nTypes:Creature Fox\nPT:1/1\nOracle:";
const ADD: &str = "Name:Test Feed\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Fade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BODY, BIG, TWO, FOUR, ADD, REMOVE], &[]),
        549,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, step);
    sc.cards(B, Battlefield, &["Forest"; 5]);
    sc
}
#[test]
fn cr_406_3_greatest_among_all_face_up_cards_in_exile() {
    for visible in [true, false] {
        let mut sc = setup(Step::PrecombatMain);
        if visible {
            sc.card(A, Exile, "Test Small Fox");
            sc.card(B, Exile, "Test Large Fox");
        }
        sc.cards(A, Battlefield, &["Forest"; 2]);
        let secret = sc.card(A, Hand, "Test Big Bird");
        let hand = sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(hand)).join(" ");
        assert!(
            text.contains("greatest mana value among cards in exile")
                && text.contains("Annihilator X"),
            "{text}"
        );
        s.pick("foretell", |_, o| {
            *o == OptionDesc::Foretell { card: secret }
        })
        .pay();
        s.cast(NAME).pay().pass_all();
        let id = s.find(A, Battlefield, NAME).unwrap();
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            if visible { 4 } else { 0 }
        );
    }
}
#[test]
fn cr_608_2h_the_counters_are_counted_on_resolution_including_last_known_values() {
    for departed in [true, false] {
        let mut sc = setup(Step::BeginningOfCombat);
        let attacker = sc.card(A, Battlefield, NAME);
        sc.cards(A, Hand, &["Test Feed", "Test Fade"]);
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Feed").target(NAME).pay().pass_all();
        if departed {
            s.cast("Test Fade").target(NAME).pay().pass_all();
        }
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all();
            assert_eq!((g.kind(), g.who()), (ChoiceKind::Sacrifice, B));
            assert_eq!(g.decision().prim, Primitive::PickN { min: 2, max: 2 });
            g.respond(Response::Pick(vec![0, 1]));
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn unrelated_grants_and_exile_aggregates_are_blocked() {
    for bad in [
        BODY.replace("AffectedDefined$ Self", "Affected$ Creature.YouCtrl"),
        BODY.replace("Count$CardCounters.P1P1", "Count$CardPower"),
        BODY.replace("GreatestCardManaCost", "GreatestCardPower"),
        BODY.replace("ValidExile Card", "ValidExile Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
