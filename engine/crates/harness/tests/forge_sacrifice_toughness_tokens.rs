//! D-2621. A token count conditional on one sacrifice's subtype.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers_in, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Rose Bell";
const BELL:&str="Name:Test Rose Bell
ManaCost:2
Types:Creature Spirit
PT:1/4
A:AB$ Token | Cost$ Sac<1/Creature.Other/another creature> | TokenScript$ test_bloom | TokenAmount$ X
SVar:X:Count$Compare Counted EQ1.Size.1
SVar:Counted:Sacrificed$Valid Card.Angel
SVar:Size:Sacrificed$CardToughness
A:AB$ ChangeZoneAll | Cost$ WB WB WB Sac<6/Blood.token/Blood token> | WithCountersType$ FINALITY | StaticEffect$ Mark | ChangeType$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield
SVar:Mark:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Vampire
Oracle:Text.";
const ANGEL: &str = "Name:Test Rose Angel\nManaCost:2\nTypes:Creature Angel\nPT:1/4\nOracle:";
const DOG: &str = "Name:Test Rose Dog\nManaCost:2\nTypes:Creature Dog\nPT:2/3\nOracle:";
const GEM: &str = "Name:Test Rose Ruby\nManaCost:1\nTypes:Artifact Blood\nOracle:";
const TOKEN: &str = "Name:Test Bloom\nManaCost:no cost\nTypes:Artifact Blood\nOracle:";
const COPY: &str = "Name:Test Bell Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem\nOracle:Copy target activated ability.";
const KILL: &str = "Name:Test Rose Thorn\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
fn pay(name: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[BELL, ANGEL, DOG, GEM, COPY, KILL],
            &[("test_bloom", TOKEN)],
        ),
        2621,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    let bell = sc.card(A, Battlefield, NAME);
    sc.cards(
        A,
        Battlefield,
        &["Test Rose Ruby", "Swamp", "Plains", "Swamp"],
    );
    sc.cards(A, Hand, &["Test Bell Echo", "Test Rose Thorn"]);
    sc.card(A, Graveyard, "Test Rose Dog");
    sc.card(B, Graveyard, "Test Rose Angel");
    let id = sc.card(A, Battlefield, name);
    sc.counters(id, CounterKind::PlusOne, 2);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(bell)).join(" ").to_lowercase();
    assert!(
        text.contains("angel")
            && text.contains("toughness")
            && text.contains("vampire")
            && text.contains("finality"),
        "{text}"
    );
    s.activate(NAME).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
    s.respond(Response::Pick(vec![0]));
    s
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
#[test]
fn a_copy_uses_the_original_subtype_and_toughness_with_counters() {
    for (name, n) in [("Test Rose Angel", 6), ("Test Rose Dog", 1)] {
        let mut s = pay(name);
        let ability = s.st.stack[0].id;
        s.cast("Test Bell Echo")
            .target_object(ability)
            .pay()
            .pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(tokens(g).len(), n);
            g.pass_all();
            assert_eq!(tokens(g).len(), 2 * n);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn six_actual_tokens_return_only_your_creatures_with_the_entry_changes() {
    let mut s = pay("Test Rose Angel");
    s.pass_all();
    let ids = tokens(&s);
    assert_eq!(ids.len(), 6);
    s.activate(NAME).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 6, max: 6 });
    assert_eq!(s.options().len(), 6);
    assert!(
        ids.iter()
            .all(|&card| s.options().contains(&OptionDesc::Card { card }))
    );
    s.respond(Response::Pick((0..6).collect()))
        .keep_graveyard_order()
        .pass_all();
    assert!(tokens(&s).is_empty());
    assert!(s.find(A, Battlefield, "Test Rose Ruby").is_some());
    assert!(s.find(B, Graveyard, "Test Rose Angel").is_some());
    for (name, kind) in [("Test Rose Angel", "Angel"), ("Test Rose Dog", "Dog")] {
        let id = s.find(A, Battlefield, name).unwrap();
        assert!(chars(&s.st, id).has_subtype(kind));
        assert!(chars(&s.st, id).has_subtype("Vampire"));
        assert_eq!(s.st.object(id).counters_of(CounterKind::FINALITY), 1);
    }
    s.cast("Test Rose Thorn")
        .target("Test Rose Angel")
        .pass_all();
    assert!(s.find(A, Exile, "Test Rose Angel").is_some());
}
#[test]
fn only_one_creature_and_the_measured_subtype_link_are_accepted() {
    let blockers =
        |text: &str| forge_test_blockers_in(&[text, ANGEL, GEM], &[("test_bloom", TOKEN)]);
    assert!(blockers(BELL).is_empty());
    for bad in [
        BELL.replace("Sac<1/", "Sac<2/"),
        BELL.replace("Sacrificed$CardToughness", "TriggeredCard$CardToughness"),
        BELL.replace("EQ1.Size.1", "GE1.Size.1"),
        BELL.replace("Sacrificed$Valid", "TriggeredCard$Valid"),
    ] {
        assert!(!blockers(&bad).is_empty(), "{bad}");
    }
}
