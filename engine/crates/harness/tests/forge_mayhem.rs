//! D-497. Mayhem tracks a discard of this object this turn.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DOG: &str = "Name:Test Howler\nManaCost:5 G\nTypes:Creature Dog\nPT:2/3\nK:Mayhem:G\nK:Cycling:0\nOracle:Text.";
const BURST: &str = "Name:Test Burst\nManaCost:5\nTypes:Instant\nK:Mayhem:0\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TOSS: &str = "Name:Test Toss\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | Cost$ 0 Discard<1/Card> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MILL: &str = "Name:Test Mill\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 1 | Defined$ You | SpellDescription$ Text.\nOracle:Text.";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DOG, BURST, TOSS, MILL], &[]),
        497,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
#[test]
fn cycling_is_a_discard_but_a_permanent_still_requires_timing_and_mana() {
    for mana in [false, true] {
        let mut sc = scene(Step::PrecombatMain);
        let hand = sc.card(A, Hand, "Test Howler");
        if mana {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(hand)).join(" ");
        assert!(text.contains("Mayhem {G}"), "{text}");
        assert!(!s.can_cast_with("Test Howler"));
        s.activate("Test Howler").pay();
        assert!(s.find(A, Graveyard, "Test Howler").is_some());
        assert!(!s.can_cast_with("Test Howler"));
        s.pass_all();
        assert_eq!(s.can_cast_with("Test Howler"), mana);
        if mana {
            s.cast_with("Test Howler").pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Howler").is_some());
        }
    }
}
#[test]
fn an_instant_can_reply_to_the_spell_that_discarded_it_and_resolves_normally() {
    let mut sc = scene(Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Burst", "Test Toss"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Toss").respond(Response::Pick(vec![0])).pay();
    let discarded = s.find(A, Graveyard, "Test Burst").unwrap();
    assert!(!s.can_cast("Test Burst"));
    assert!(s.can_cast_with("Test Burst"));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast_with("Test Burst").pay().pass_all();
        assert_eq!(g.st.player(A).life, 42);
        let new = g.find(A, Graveyard, "Test Burst").unwrap();
        assert_ne!(discarded, new);
        assert!(!g.can_cast_with("Test Burst"));
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn permission_expires_even_for_an_instant_at_end_of_turn() {
    let mut sc = scene(Step::End);
    sc.cards(A, Hand, &["Test Burst", "Test Toss"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Toss")
        .respond(Response::Pick(vec![0]))
        .pay()
        .pass_all();
    assert!(s.can_cast_with("Test Burst"));
    let turn = s.st.turn.turn_number;
    s.pass_all();
    assert!(s.st.turn.turn_number > turn);
    assert_eq!(s.who(), B);
    assert!(!s.can_cast_with("Test Burst"));
    s.pass();
    assert_eq!(s.who(), A);
    assert!(!s.can_cast_with("Test Burst"));
}
#[test]
fn milling_is_not_discarding() {
    let mut sc = scene(Step::PrecombatMain);
    sc.card(A, Hand, "Test Mill");
    sc.card(A, Library, "Test Burst");
    let mut s = Script::new(sc.build());
    s.cast("Test Mill").pass_all();
    assert!(s.find(A, Graveyard, "Test Burst").is_some());
    assert!(!s.can_cast_with("Test Burst"));
}
#[test]
fn unmodeled_prices_and_priced_lands_stay_blocked() {
    for bad in [
        DOG.replace("Mayhem:G", "Mayhem:no cost"),
        DOG.replace("Mayhem:G", "Mayhem:2:3"),
        DOG.replace("Mayhem:G", "Mayhem:Discard<1/Card>"),
        "Name:Test Fen\nManaCost:no cost\nTypes:Land\nK:Mayhem:2\nOracle:Text.".to_string(),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const MARSH: &str = "Name:Test Falling Marsh\nManaCost:no cost\nTypes:Land\nK:Mayhem\nA:AB$ Mana | Cost$ T | Produced$ B | SpellDescription$ Text.\nOracle:Mayhem";
#[test]
fn a_discarded_land_uses_a_normal_land_play() {
    use engine_core::OptionDesc;
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MARSH, TOSS], &[]),
        499,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Toss", "Test Falling Marsh"]);
    sc.card(A, Graveyard, "Test Falling Marsh");
    let mut s = Script::new(sc.build());
    s.cast("Test Toss").respond(Response::Pick(vec![0])).pay();
    let play = |_: &Script, o: &OptionDesc| matches!(o, OptionDesc::PlayLand { .. });
    assert!(!s.has(play));
    s.pass_all();
    let gy = s.st.zones.list(Graveyard, A);
    let discarded = *gy
        .iter()
        .find(|id| s.st.object(**id).arrived.discarded)
        .unwrap();
    let text = rules_text(s.st.card_def(discarded)).join(" ");
    assert!(
        text.contains("Mayhem") && text.contains("discarded it this turn"),
        "{text}"
    );
    assert!(!s.can_cast_with("Test Falling Marsh"));
    assert_eq!(s.options().iter().filter(|o| play(&s, o)).count(), 1);
    s.pick("discarded land", |_, o| {
        *o == OptionDesc::PlayLand { card: discarded }
    });
    let land = s.find(A, Battlefield, "Test Falling Marsh").unwrap();
    assert_eq!(s.st.object(land).arrived.from, Some(Graveyard));
    assert_eq!(s.st.player(A).lands_played_this_turn, 1);
    assert!(s.st.stack.is_empty());
    assert!(!s.has(play));
    assert!(!forge_test_blockers(&DOG.replace("Mayhem:G", "Mayhem")).is_empty());
}
