//! D-1227. Combined target values and a chapter's remaining instructions.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRONT: &str = "Test Lantern Fox";
const BACK: &str = "Test Fox Passage";
const STORY: &str = "Name:Test Lantern Fox
ManaCost:G
Types:Creature Fox
PT:1/2
A:AB$ ChangeZone | Cost$ PayLife<1> | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Open | SpellDescription$ Text.
SVar:Open:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Fox Passage
ManaCost:no cost
Colors:green
Types:Enchantment Saga
K:Chapter:1:Call
SVar:Call:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | TargetMin$ 0 | TargetMax$ Number | ValidTgts$ Creature.YouOwn | MaxTotalTargetCMC$ 3 | SubAbility$ Hide | SpellDescription$ Text.
SVar:Number:Count$ValidGraveyard Creature.YouOwn
SVar:Hide:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Close
SVar:Close:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const TINY: &str = "Name:Test Tiny Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const LARGE: &str = "Name:Test Large Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/1\nOracle:";
const HUGE: &str = "Name:Test Huge Bird\nManaCost:4\nTypes:Creature Bird\nPT:3/2\nOracle:";
const BANISH: &str = "Name:Test Close Gate\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Break Gate\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[STORY, TINY, LARGE, HUGE, BANISH, BREAK], &[]),
        1227,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, FRONT);
    let old = sc.card(A, Exile, FRONT);
    sc.cards(A, Hand, &["Test Close Gate", "Test Break Gate"]);
    sc.cards(
        A,
        Graveyard,
        &["Test Tiny Bird", "Test Large Bird", "Test Huge Bird"],
    );
    let foreign = sc.card(B, Graveyard, "Test Tiny Bird");
    let mut s = Script::new(sc.build());
    s.activate(FRONT).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    let back = s.find(A, Battlefield, BACK).unwrap();
    let text = rules_text(s.st.card_def(back)).join(" ");
    for phrase in ["total mana value", "your graveyard", "exile", "battlefield"] {
        assert!(text.to_lowercase().contains(phrase), "{text}");
    }
    assert!(!s.has(|g,o|matches!(o,OptionDesc::Target{target:Target::Object(id)} if *id==foreign||g.name(*id)=="Test Huge Bird")));
    (s, old, back)
}

#[test]
fn partial_target_loss_does_not_stop_the_single_source_return() {
    let (mut s, old, back) = setup();
    s.target("Test Tiny Bird").target("Test Large Bird");
    s.cast("Test Close Gate")
        .target("Test Tiny Bird")
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Tiny Bird").is_some());
    assert!(s.find(A, Battlefield, "Test Large Bird").is_some());
    assert!(s.find(A, Graveyard, "Test Huge Bird").is_some());
    assert_eq!(s.find(A, Exile, FRONT), Some(old));
    assert_ne!(s.find(A, Battlefield, FRONT).unwrap(), back);
}

#[test]
fn no_targets_still_allows_the_saga_to_return_after_restore() {
    let (mut s, old, _) = setup();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![])).pass_all();
        assert!(g.find(A, Battlefield, FRONT).is_some());
        assert_eq!(g.find(A, Exile, FRONT), Some(old));
        assert_eq!(g.st.zones.battlefield.len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn all_targets_illegal_leaves_the_saga_for_state_based_actions() {
    let (mut s, old, _) = setup();
    s.target("Test Tiny Bird").respond(Response::Pick(vec![]));
    s.cast("Test Close Gate")
        .target("Test Tiny Bird")
        .pass_all()
        .pass_all();
    assert_eq!(s.find(A, Exile, FRONT), Some(old));
    assert!(s.find(A, Graveyard, FRONT).is_some());
    assert!(s.st.zones.battlefield.is_empty());
}

#[test]
fn destroyed_source_leaves_the_targets_and_other_exile_alone() {
    let (mut s, old, _) = setup();
    s.target("Test Tiny Bird").target("Test Large Bird");
    s.cast("Test Break Gate").target(BACK).pass_all().pass_all();
    assert_eq!(s.find(A, Exile, FRONT), Some(old));
    assert!(s.find(A, Graveyard, FRONT).is_some());
    assert!(s.find(A, Battlefield, "Test Tiny Bird").is_some());
    assert!(s.find(A, Battlefield, "Test Large Bird").is_some());
}

#[test]
fn unknown_exile_or_return_changes_block_the_whole_definition() {
    for bad in [
        STORY.replace(
            "SubAbility$ Hide",
            "SubAbility$ Hide | WithCountersType$ P1P1",
        ),
        STORY.replace("SubAbility$ Close", "SubAbility$ Close | Optional$ True"),
        STORY.replace("SubAbility$ Close", "SubAbility$ Close | Defined$ Targeted"),
        STORY.replace(
            "SVar:Close:DB$ ChangeZone",
            "SVar:Close:DB$ ChangeZone | Tapped$ True",
        ),
        STORY.replace(
            "SVar:Close:DB$ ChangeZone",
            "SVar:Close:DB$ ChangeZone | GainControl$ True",
        ),
        STORY.replace(
            "Count$ValidGraveyard Creature.YouOwn",
            "Count$ValidGraveyard Land",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
