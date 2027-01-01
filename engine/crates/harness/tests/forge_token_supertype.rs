//! D-2410. CR 613.1d, 702.40a, 707.2, 707.10f (2026-11-06).
use card_model::{CounterKind as K, Supertype, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const OOZE: &str = "Name:Test Frost Tide\nManaCost:0\nTypes:Legendary Snow Creature Ooze\nPT:1/1\n\
 K:Storm\n\
 S:Mode$ Continuous | Affected$ Card.token+Self | RemoveType$ Legendary | Description$ Text.\n\
 K:etbCounter:P1P1:Other:no Condition:Text.\nSVar:Other:Count$LastStateBattlefield Ooze.YouCtrl+Other\nOracle:Storm";
const SMALL: &str = "Name:Test Frost Drop\nManaCost:0\nTypes:Creature Ooze\nPT:1/1\nOracle:";
const COPY: &str = "Name:Test Frost Twin\nManaCost:0\nTypes:Creature Illusion\nPT:1/1\n\
 K:ETBReplacement:Copy:Find:Optional\nSVar:Find:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const EARLY: &str = "Name:Test Frost Spark\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Frost Wind\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const OLD: &str = "Name:Test Frost History\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.Historic+YouCtrl | AddType$ Bird | Description$ Text.\nOracle:Text.";
const NEW: &str = "Name:Test Frost Future\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.nonLegendary+YouCtrl | AddType$ Cat | Description$ Text.\nOracle:Text.";

fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[card, SMALL, COPY, EARLY, DENY, OLD, NEW], &[]),
        2410,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(B, Battlefield, "Test Frost Drop");
    sc.cards(A, Hand, &["Test Frost Spark", "Test Frost Tide"]);
    sc
}

fn token(s: &Script) -> ObjectId {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .find(|&id| s.st.object(id).is_token)
        .unwrap()
}

#[test]
fn storm_copies_enter_one_at_a_time_counting_the_earlier_tokens() {
    let mut sc = scene(OOZE);
    sc.card(A, Battlefield, "Test Frost Drop");
    sc.card(A, Hand, "Test Frost Spark");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, "Test Frost Tide").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("legendary") && text.contains("it's a token"),
        "{text}"
    );
    s.cast("Test Frost Spark")
        .pass_all()
        .cast("Test Frost Spark")
        .pass_all()
        .cast("Test Frost Tide")
        .pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    let mut token_counts = Vec::new();
    let mut originals = 0;
    for &id in &s.st.zones.battlefield {
        let c = chars(&s.st, id);
        if c.name != "Test Frost Tide" {
            continue;
        }
        let copy = s.st.object(id).is_token;
        assert_eq!(c.supertypes.contains(&Supertype::Legendary), !copy);
        assert!(c.supertypes.contains(&Supertype::Snow));
        let n = s.st.object(id).counters_of(K::PlusOne);
        if copy {
            token_counts.push(n);
        } else {
            originals += 1;
            assert_eq!(n, 3);
        }
    }
    token_counts.sort();
    assert_eq!(token_counts, [1, 2]);
    assert_eq!(originals, 1);
}

#[test]
fn a_nontoken_copy_of_the_token_keeps_the_legendary_supertype() {
    let mut sc = scene(&OOZE.replace("Card.token+Self", "Card.Self+token"));
    sc.card(A, Hand, "Test Frost Twin");
    sc.card(B, Hand, "Test Frost Wind");
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Spark")
        .pass_all()
        .cast("Test Frost Tide")
        .pass_all()
        .pass_all();
    let ooze = token(&s);
    assert_eq!(s.st.object(ooze).counters_of(K::PlusOne), 0);
    assert!(
        !chars(&s.st, ooze)
            .supertypes
            .contains(&Supertype::Legendary)
    );
    let original = s.st.stack[0].id;
    s.pass()
        .cast("Test Frost Wind")
        .target_object(original)
        .pass_all();
    s.cast("Test Frost Twin")
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Card { card: ooze });
    let twin = s.find(A, Battlefield, "Test Frost Twin").unwrap();
    assert!(!s.st.object(twin).is_token);
    let c = chars(&s.st, twin);
    assert!(c.supertypes.contains(&Supertype::Legendary));
    assert_eq!(c.name, "Test Frost Tide");
    assert_eq!(s.st.object(twin).counters_of(K::PlusOne), 1);
}

#[test]
fn earlier_layer_four_effects_wait_for_the_legendary_change() {
    let mut sc = scene(OOZE);
    sc.cards(A, Battlefield, &["Test Frost History", "Test Frost Future"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Spark")
        .pass_all()
        .cast("Test Frost Tide")
        .pass_all()
        .pass_all()
        .pass_all();
    let copy = token(&s);
    let original =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| !s.st.object(id).is_token && chars(&s.st, id).name == "Test Frost Tide")
            .unwrap();
    for id in [copy, original] {
        let c = chars(&s.st, id);
        assert_eq!(c.has_subtype("Bird"), id == original);
        assert_eq!(c.has_subtype("Cat"), id == copy);
    }
}

#[test]
fn the_flag_does_not_apply_to_all_tokens_or_to_unrelated_cards() {
    for bad in [
        OOZE.replace("Card.token+Self", "Card.token"),
        OOZE.replace("Card.token+Self", "Card.Self"),
        OOZE.replace("Card.token+Self", "Card.token+Self+attacking"),
        OOZE.replace(
            "RemoveType$ Legendary",
            "RemoveType$ Legendary | AffectedZone$ Graveyard",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
