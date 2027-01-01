//! D-304. See docs/rules-notes/d304-entering-names.md.
use card_model::{CardType, ContinuousEffect};
use engine_core::actions::{GameAction, execute};
use engine_core::testing::Scenario;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, GameConfig, ObjectId, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str = "Test Amber Lark";
const RECORD: &str = "Test Census";
const WATCH: &str = "Name:Test Census\nManaCost:2\nTypes:Enchantment\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.!token+YouCtrl | TriggerZones$ Battlefield | CheckSVar$ Distinct | Execute$ Heal | TriggerDescription$ Whenever a nontoken creature enters under your control, if it doesn't have the same name as another creature you control or a creature card in your graveyard, you gain 3 life.\n\
    SVar:Heal:DB$ GainLife | LifeAmount$ 3 | ConditionCheckSVar$ Distinct\n\
    SVar:Distinct:TriggeredCard$Valid Card.doesNotShareNameWith YourGraveyard+doesNotShareNameWith OtherYourBattlefield\n\
    Oracle:Whenever a nontoken creature enters under your control, if it doesn't have the same name as another creature you control or a creature card in your graveyard, you gain 3 life.";
const LARK: &str =
    "Name:Test Amber Lark\nManaCost:0\nTypes:Artifact Creature Bird\nPT:1/1\nOracle:";
const SMASH: &str = "Name:Test Sweep Lark\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Hatch Lark\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Retreat Lark\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Recall Larks\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const BLINK: &str = "Name:Test Vanish Lark\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Return | SpellDescription$ Text.\n\
    SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Forget\n\
    SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";

fn game() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, LARK, SMASH, COPY, BOUNCE, RETURN, BLINK], &[]),
        304,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, BIRD);
    let source = sc.card(A, Battlefield, RECORD);
    (sc, source)
}
#[test]
fn matching_creatures_count_in_both_zones_for_that_player_only() {
    for zone in [Battlefield, Graveyard] {
        for owner in [A, B] {
            let (mut sc, _) = game();
            sc.card(owner, zone, BIRD);
            let mut s = Script::new(sc.build());
            s.cast(BIRD).pay().pass_all();
            assert_eq!(s.st.stack.len(), usize::from(owner == B));
        }
    }
}

#[test]
fn noncreatures_and_the_entering_object_itself_are_excluded() {
    let (mut sc, source) = game();
    let old = sc.card(A, Battlefield, BIRD);
    let mut s = Script::new(sc.build());
    let card = s.st.object(source).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source,
            card,
            controller: A,
            affected: vec![old],
            effects: vec![ContinuousEffect::RemoveTypes(vec![CardType::Creature])],
            until_end_of_turn: false,
        },
    );
    assert!(!engine_core::layers::chars(&s.st, old).is(CardType::Creature));
    let before = s.st.player(A).life;
    s.cast(BIRD).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, before + 3);
}
#[test]
fn simultaneous_entrants_see_one_another() {
    let (mut sc, _) = game();
    sc.cards(A, Graveyard, &[BIRD, BIRD]);
    sc.card(A, Hand, "Test Recall Larks");
    let mut s = Script::new(sc.build());
    s.cast("Test Recall Larks").pay().pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 3);
    assert!(s.st.stack.is_empty());
}
#[test]
fn recheck_after_a_zone_change_or_token_copy() {
    for (name, triggered, drawn) in [
        ("Test Sweep Lark", 1, 0),
        ("Test Hatch Lark", 1, 0),
        ("Test Retreat Lark", 1, 1),
        ("Test Vanish Lark", 2, 1),
    ] {
        let (mut sc, _) = game();
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        let before = s.st.player(A).life;
        s.cast(BIRD).pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let id = s.find(A, Battlefield, BIRD).unwrap();
        s.cast(name).target_object(id).pass_all();
        assert_eq!(s.st.stack.len(), triggered, "{name}");
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        for _ in 0..triggered {
            s.pass_all();
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).life, before + 3 * drawn, "{name}");
    }
}
#[test]
fn unpaired_comparisons_and_other_scopes_do_not_compile() {
    for bad in [
        WATCH.replace(" | CheckSVar$ Distinct", ""),
        WATCH.replace(" | ConditionCheckSVar$ Distinct", ""),
        WATCH.replace(
            "ConditionCheckSVar$ Distinct",
            "ConditionCheckSVar$ Distinct | ConditionSVarCompare$ EQ0",
        ),
        WATCH.replace("YourGraveyard", "YourHand"),
        WATCH.replace(
            "another creature you control",
            "another permanent you control",
        ),
        WATCH.replace("Destination$ Battlefield", "Destination$ Hand"),
        WATCH.replace(
            " | CheckSVar$ Distinct",
            " | CheckSVar$ Distinct | SVarCompare$ EQ0",
        ),
        WATCH.replace(
            "Creature.!token+YouCtrl |",
            "Creature.!token+YouCtrl+doesNotShareNameWith OtherYourBattlefield |",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
