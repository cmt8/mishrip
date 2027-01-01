//! D-543. See docs/rules-notes/d543-return-and-exile.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Road Horn";
const BIRD: &str = "Test Road Bird";
const HORN:&str="Name:Test Road Horn
ManaCost:1
Types:Artifact
A:AB$ ChangeZone | Cost$ T | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | SorcerySpeed$ True | RememberChanged$ True | SubAbility$ Speed | SpellDescription$ Text.
SVar:Speed:DB$ Animate | Defined$ Remembered | Keywords$ Haste | LeaveBattlefield$ Exile | sVars$ AttackHint | Duration$ Permanent | AtEOT$ Exile | SubAbility$ Clear
SVar:AttackHint:SVar:MustAttack:True
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:{T}: Return target creature card from your graveyard to the battlefield. It gains haste. Exile it at the beginning of the next end step. If it would leave the battlefield for another zone, exile it instead. Activate only as a sorcery.";
const CREATURE: &str = "Name:Test Road Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/3\nOracle:";
const BOUNCE: &str = "Name:Test Road Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Road Kill\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ARTIFACT: &str = "Name:Test Shatter Horn\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const BLINK:&str="Name:Test Trail
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Again | SpellDescription$ Text.
SVar:Again:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
fn returned() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HORN, CREATURE, BOUNCE, KILL, ARTIFACT, BLINK], &[]),
        543,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let horn = sc.card(A, Battlefield, NAME);
    sc.card(A, Graveyard, BIRD);
    sc.cards(
        A,
        Hand,
        &[
            "Test Road Kill",
            "Test Road Wind",
            "Test Shatter Horn",
            "Test Trail",
        ],
    );
    sc.turn(A, Step::PostcombatMain);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(horn)).join(" ");
    assert!(
        text.contains("haste") && text.contains("instead") && text.contains("next end step"),
        "{text}"
    );
    s.activate(NAME).target(BIRD).pay().pass_all();
    let id = s.find(A, Battlefield, BIRD).unwrap();
    assert!(chars(&s.st, id).keywords.contains(&Keyword::Haste));
    s.cast("Test Shatter Horn").target(NAME).pay().pass_all();
    s
}
#[test]
fn cr_614_1a_replaces_destruction_and_return_to_hand_after_losing_the_source() {
    for spell in ["Test Road Kill", "Test Road Wind"] {
        let mut s = returned();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.cast(spell).target(BIRD).pay().pass_all();
            assert!(g.find(A, Exile, BIRD).is_some());
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn cr_603_7b_delayed_exile_survives_source_departure() {
    let mut s = returned();
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Exile, BIRD).is_some());
}
#[test]
fn cr_400_7j_exile_and_return_creates_a_fresh_permanent() {
    let mut s = returned();
    let id = s.find(A, Battlefield, BIRD).unwrap();
    s.cast("Test Trail").target(BIRD).pay().pass_all();
    let back = s.find(A, Battlefield, BIRD).unwrap();
    assert_ne!(back, id);
    assert!(!chars(&s.st, back).keywords.contains(&Keyword::Haste));
    s.cast("Test Road Wind").target(BIRD).pay().pass_all();
    assert!(s.find(A, Hand, BIRD).is_some());
}
#[test]
fn block_other_destinations_durations_and_unhandled_svars() {
    for bad in [
        HORN.replace("LeaveBattlefield$ Exile", "LeaveBattlefield$ Hand"),
        HORN.replace("Duration$ Permanent", "Duration$ EOT"),
        HORN.replace("SVar:MustAttack:True", "SVar:Unknown:True"),
        HORN.replace("Destination$ Battlefield", "Destination$ Hand"),
        HORN.replace("sVars$ AttackHint", "sVars$ BadName"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
