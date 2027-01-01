//! D-2033. See docs/rules-notes/d2033-prevention-source-counter.md.
use card_model::describe::rules_text;
const CHARGE: card_model::CounterKind = card_model::CounterKind::CHARGE;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BELL: &str = "Name:Test Hollow Bell\nManaCost:2\nTypes:Artifact\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Card,Emblem | ValidTarget$ You | PreventionEffect$ True | AlwaysReplace$ True | ExecuteMode$ PerSource | ReplaceWith$ Pay | Description$ Text.\n\
 SVar:Pay:DB$ PutCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1\n\
 T:Mode$ Always | TriggerZones$ Battlefield | IsPresent$ Card.Self+counters_GE3_CHARGE | Execute$ Break | TriggerDescription$ Text.\n\
 SVar:Break:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | Defined$ Self\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Fall | TriggerDescription$ Text.\n\
 SVar:Fall:DB$ LosesGame | Defined$ You\nOracle:Text.";
const HIT: &str = "Name:Test Hollow Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 5 | SpellDescription$ Text.\nOracle:Text.";
const LAW: &str = "Name:Test Hollow Law\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPreventDamage | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Hollow Echo\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ AddCounter | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | ActiveZones$ Battlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceCounter | Amount$ Count | ChooseCounter$ True\nSVar:Count:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const FOX: &str = "Name:Test Hollow Fox\nManaCost:1\nTypes:Creature Fox\nPT:3/1\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BELL, HIT, LAW, DOUBLE, FOX], &[]),
        2033,
    );
    for p in [A, B] {
        sc.library(p, "Island", 15);
    }
    sc
}

#[test]
fn cr615_12_the_counter_is_independent_of_damage_prevented() {
    for (unpreventable, double) in [(false, false), (true, false), (false, true)] {
        let mut sc = scene();
        let bell = sc.card(B, Battlefield, "Test Hollow Bell");
        if unpreventable {
            sc.card(A, Battlefield, "Test Hollow Law");
        }
        if double {
            sc.card(B, Battlefield, "Test Hollow Echo");
        }
        sc.cards(A, Hand, &["Test Hollow Spark", "Test Hollow Spark"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(bell)).join(" ");
        assert!(text.contains("charge counter on this artifact"), "{text}");
        s.cast("Test Hollow Spark").target_player(A).pass_all();
        assert_eq!(s.st.player(A).life, 35);
        assert_eq!(s.st.object(bell).counters_of(CHARGE), 0);
        s.cast("Test Hollow Spark").target_player(B).pass_all();
        assert_eq!(s.st.player(B).life, if unpreventable { 35 } else { 40 });
        assert_eq!(
            s.st.object(bell).counters_of(CHARGE),
            if double { 2 } else { 1 }
        );
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn simultaneous_dealers_each_add_one_and_a_single_state_trigger_exiles_the_source() {
    let mut sc = scene();
    sc.turn(A, Step::BeginningOfCombat);
    sc.cards(A, Battlefield, &["Test Hollow Fox", "Test Hollow Fox"]);
    let bell = sc.card(B, Battlefield, "Test Hollow Bell");
    sc.counters(bell, CHARGE, 1);
    let mut s = Script::new(sc.build());
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
    }
    s.pass_all();
    if s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.st.object(bell).counters_of(CHARGE), 3);
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.stack.len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert!(g.find(B, Exile, "Test Hollow Bell").is_some());
        assert_eq!(g.st.stack.len(), 1);
        assert!(g.st.in_game(B));
        g.pass_all();
        assert!(!g.st.in_game(B));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn reject_counter_destination_or_unsupported_prevention_variants() {
    for bad in [
        BELL.replace(
            "Defined$ Self | CounterType",
            "Defined$ ReplacedTarget | CounterType",
        ),
        BELL.replace("CounterNum$ 1", "CounterNum$ 2"),
        BELL.replace("AlwaysReplace$ True | ", ""),
        BELL.replace("PerSource", "PerTarget"),
        BELL.replace("ValidTarget$ You", "ValidTarget$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
