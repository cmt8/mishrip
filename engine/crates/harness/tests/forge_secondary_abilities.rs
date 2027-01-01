//! D-1615. See docs/rules-notes/d1615-secondary-abilities.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RING:&str="Name:Test Tide Ring
ManaCost:1
Types:Artifact Equipment
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddTrigger$ Cast & Read | Description$ Text.
SVar:Cast:Mode$ SpellCast | ValidCard$ Card.nonCreature | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.
SVar:Read:Mode$ Drawn | ValidCard$ Card.YouCtrl | Number$ 3 | TriggerZones$ Battlefield | Execute$ Grow | Secondary$ True | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1
Oracle:Text.";
const ELF: &str = "Name:Test Reader\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nOracle:";
const READ: &str = "Name:Test Research\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 4 | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Rust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const SHADE:&str="Name:Test Sea Shade
ManaCost:2
Types:Creature Shade
PT:2/3
S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ 1 | AddToughness$ 1 | AddKeyword$ Menace | CheckSVar$ Life | SVarCompare$ GTStart | Description$ Text.
S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ 4 | AddToughness$ 4 | Secondary$ True | CheckSVar$ Life | SVarCompare$ GEHigh | Description$ Text.
SVar:Life:Count$YourLifeTotal
SVar:Start:Count$YourStartingLife
SVar:High:Count$YourStartingLife/Plus.10
Oracle:Text.";
const COAT:&str="Name:Test Twin Cloak
ManaCost:1
Types:Artifact Equipment
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Reach | Condition$ PlayerTurn | Description$ Text.
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Deathtouch | Condition$ NotPlayerTurn | Secondary$ True | Description$ Text.
Oracle:Text.";
fn setup(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RING, ELF, READ, CUT, SHADE, COAT], &[]),
        1615,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}
#[test]
fn a_granted_cast_and_draw_ability_belongs_to_the_bearer() {
    let mut sc = setup(A);
    let ring = sc.card(A, Battlefield, "Test Tide Ring");
    let elf = sc.card(B, Battlefield, "Test Reader");
    sc.attach(ring, elf);
    sc.card(A, Hand, "Test Research");
    sc.card(B, Hand, "Test Research");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(ring)).join(" ");
    assert!(
        text.contains("noncreature") && text.contains("third"),
        "{text}"
    );
    s.cast("Test Research").pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(elf).counters_of(CounterKind::PlusOne), 0);
    s.pass().cast("Test Research");
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.object(elf).counters_of(CounterKind::PlusOne), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).drawn_this_turn, 4);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(elf).counters_of(CounterKind::PlusOne), 2);
}
#[test]
fn a_pending_trigger_keeps_its_source_after_equipment_leaves() {
    let mut sc = setup(B);
    let ring = sc.card(A, Battlefield, "Test Tide Ring");
    let elf = sc.card(B, Battlefield, "Test Reader");
    sc.attach(ring, elf);
    sc.card(A, Hand, "Test Rust");
    sc.cards(B, Hand, &["Test Research", "Test Reader"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Reader").pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Research")
        .pass()
        .cast("Test Rust")
        .target_object(ring)
        .pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all().pass_all();
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.object(elf).counters_of(CounterKind::PlusOne), 1);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cumulative_and_complementary_static_conditions_use_their_own_tests() {
    for (active, life, power) in [(A, 40, 2), (B, 41, 3), (A, 49, 3), (B, 50, 7)] {
        let mut sc = setup(active);
        sc.life(A, life);
        let shade = sc.card(A, Battlefield, "Test Sea Shade");
        let cloak = sc.card(A, Battlefield, "Test Twin Cloak");
        sc.attach(cloak, shade);
        let s = Script::new(sc.build());
        let c = chars(&s.st, shade);
        assert_eq!(c.power, Some(power));
        assert_eq!(c.has(Keyword::Menace), life > 40);
        assert_eq!(c.has(Keyword::Reach), active == A);
        assert_eq!(c.has(Keyword::Deathtouch), active != A);
    }
}
#[test]
fn secondary_does_not_hide_unknown_conditions_or_unmatched_trigger_bodies() {
    for bad in [
        RING.replace("Secondary$ True", "OptionalDecider$ You | Secondary$ True"),
        RING.replace("Secondary$ True", "Secondary$ Maybe"),
        SHADE.replace("Secondary$ True", "Secondary$ Unknown"),
        SHADE.replace("GEHigh", "GEUnsupported"),
        COAT.replace("Secondary$ True", "Secondary$ True | Extra$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
