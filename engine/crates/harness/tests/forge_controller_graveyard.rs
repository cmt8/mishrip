//! D-571. See docs/rules-notes/d571-controller-graveyard.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Grave Tide";
const CHARM: &str = "Name:Test Grave Tide\nManaCost:0\nTypes:Instant\n\
A:SP$ Charm | Choices$ Stop,Drop\n\
SVar:Stop:DB$ Counter | TargetType$ Spell | ValidTgts$ Card | TargetsWithControllerProperty$ cmcLECardsInGraveyard | SpellDescription$ Text.\n\
SVar:Drop:DB$ Destroy | ValidTgts$ Creature | TargetsWithControllerProperty$ cmcLECardsInGraveyard | SpellDescription$ Text.\nOracle:Choose one —\\n• Counter target spell with mana value less than or equal to the number of cards in its controller's graveyard.\\n• Destroy target creature with mana value less than or equal to the number of cards in its controller's graveyard.";
const WOLF: &str = "Test Reed Wolf";
const CUB: &str = "Name:Test Reed Wolf\nManaCost:2\nTypes:Creature Wolf\nPT:2/2\nOracle:";
const STORM: &str = "Name:Test Brackish Growth\nManaCost:X\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:You gain X life.";
const PULL: &str = "Name:Test File\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Cold Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CHARM, CUB, STORM, PULL, TAKE], &[]),
        571,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::CastSpell{card}if *card==id))
}
#[test]
fn cr_202_3e_announced_x_and_the_casters_graveyard_control_the_limit() {
    for x in [0, 1, 2] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
        sc.card(A, Hand, "Test Brackish Growth");
        sc.card(A, Graveyard, "Forest");
        let tide = sc.card(B, Hand, NAME);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(tide)).join(" ");
        assert_eq!(
            words.matches("its controller's graveyard").count(),
            2,
            "{words}"
        );
        s.cast("Test Brackish Growth").x(x).pay().pass();
        assert_eq!(offered(&s, tide), x <= 1);
        if x <= 1 {
            let spell = s.st.stack[0].id;
            s.cast(NAME);
            assert!(!s.has(|_, o| matches!(o, OptionDesc::Mode { index: 1 })));
            s.mode(0).target_object(spell).pay().pass_all();
            assert!(s.st.stack.is_empty());
        }
    }
}
#[test]
fn cr_608_2b_removing_a_card_in_response_invalidates_the_counter() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Brackish Growth");
    let card = sc.card(A, Graveyard, "Forest");
    sc.cards(B, Hand, &[NAME, "Test File"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Brackish Growth").x(1).pay().pass();
    let spell = s.st.stack[0].id;
    s.cast(NAME)
        .mode(0)
        .target_object(spell)
        .pay()
        .cast("Test File")
        .target_object(card)
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 41);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_608_2b_the_new_controller_can_change_creature_legality() {
    for steal in [false, true] {
        let mut sc = scene();
        let wolf = sc.card(B, Battlefield, WOLF);
        sc.cards(B, Graveyard, &["Forest", "Island"]);
        let tide = sc.card(A, Hand, NAME);
        sc.card(A, Hand, "Test Cold Theft");
        let mut s = Script::new(sc.build());
        assert!(offered(&s, tide));
        s.cast(NAME).mode(1).target_object(wolf).pay();
        if steal {
            s.cast("Test Cold Theft")
                .target_object(wolf)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.zones.battlefield.contains(&wolf), steal);
    }
}
#[test]
fn other_controller_properties_and_extra_filters_remain_blocked() {
    for bad in [
        CHARM.replace("cmcLECardsInGraveyard", "powerLECardsInGraveyard"),
        CHARM.replace("cmcLECardsInGraveyard", "cmcLTCardsInGraveyard"),
        CHARM.replace("ValidTgts$ Creature", "ValidTgts$ Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
