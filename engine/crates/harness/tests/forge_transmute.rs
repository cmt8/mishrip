//! D-379. The discarded card determines the search. Only the transmute cost is paid.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RAT: &str = "Name:Test Sealed Rat\nManaCost:1 B\nTypes:Creature Rat\nPT:1/1\nK:Transmute:1 U U\nOracle:Transmute {1}{U}{U} (Discard this card and search for a card with its mana value, reveal it and put it into your hand. Then shuffle. Activate only as a sorcery.)";
const DOCK: &str = "Name:Test Sealed Dock\nManaCost:no cost\nTypes:Land\nK:Transmute:1 U U\nOracle:Transmute {1}{U}{U} (Discard this card and search for a card with its mana value, reveal it and put it into your hand. Then shuffle. Activate only as a sorcery.)";
const MATCH: &str = "Name:Test Scale\nManaCost:U U\nTypes:Artifact\nOracle:Text.";
const PRICE: &str = "Name:Test Coin\nManaCost:1 U U\nTypes:Artifact\nOracle:Text.";
const FAST: &str = "Name:Test Short Fog\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(step: Step, mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[RAT, DOCK, MATCH, PRICE, FAST], &[]),
        379,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, step);
    for _ in 0..mana {
        sc.card(A, Battlefield, "Island");
    }
    sc.card(A, Library, "Test Scale");
    sc.card(A, Library, "Test Coin");
    sc
}
fn available(s: &Script, source: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source))
}
#[test]
fn search_exactly_the_discarded_cards_value_then_reveal_and_shuffle() {
    let mut sc = scene(Step::PrecombatMain, 3);
    let source = sc.card(A, Hand, "Test Sealed Rat");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ").to_lowercase();
    assert!(
        text.contains("mana value 2") && text.contains("only as a sorcery"),
        "{text}"
    );
    assert!(available(&s, source));
    s.activate("Test Sealed Rat").pay();
    assert!(s.find(A, Graveyard, "Test Sealed Rat").is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::SpellCast { .. } | Event::Cycled { .. })),
        0
    );
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 1);
    let shown = s.count(|e| matches!(e, Event::Revealed { .. }));
    let shuffled = s.count(|e| matches!(e, Event::Shuffled { .. }));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick(
        "matching value",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Scale"),
    );
    assert!(s.find(A, Hand, "Test Scale").is_some());
    assert!(s.find(A, Library, "Test Coin").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), shown + 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::Shuffled { .. })),
        shuffled + 1
    );
}
#[test]
fn land_finds_zero_and_a_qualified_search_can_fail() {
    for take in [true, false] {
        let mut sc = scene(Step::PrecombatMain, 3);
        sc.card(A, Hand, "Test Sealed Dock");
        sc.card(A, Library, "Test Short Fog");
        let mut s = Script::new(sc.build());
        s.activate("Test Sealed Dock").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().len(), 9);
        let shuffled = s.count(|e| matches!(e, Event::Shuffled { .. }));
        if take {
            s.pick(
                "zero cost",
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Short Fog"),
            );
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.find(A, Hand, "Test Short Fog").is_some(), take);
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { .. })),
            shuffled + 1
        );
    }
}
#[test]
fn only_in_hand_at_sorcery_speed_with_enough_mana() {
    for (step, mana) in [
        (Step::PrecombatMain, 2),
        (Step::Upkeep, 3),
        (Step::PrecombatMain, 3),
    ] {
        let mut sc = scene(step, mana);
        let hand = sc.card(A, Hand, "Test Sealed Rat");
        let other = sc.card(A, Battlefield, "Test Sealed Rat");
        let dead = sc.card(A, Graveyard, "Test Sealed Rat");
        sc.card(A, Hand, "Test Short Fog");
        let mut s = Script::new(sc.build());
        assert!(!available(&s, other) && !available(&s, dead));
        assert_eq!(
            available(&s, hand),
            mana == 3 && step == Step::PrecombatMain
        );
        s.cast("Test Short Fog");
        assert!(!available(&s, hand));
    }
}
#[test]
fn unsupported_costs_are_not_erased() {
    for text in ["1 U U Discard<1/Card>", "Unknown", "1 U U:extra"] {
        assert!(
            !forge_test_blockers(&RAT.replace("Transmute:1 U U", &format!("Transmute:{text}")))
                .is_empty()
        );
    }
}
