//! D-1302. Timing and price share the same first-cast history.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PERMIT:&str="Name:Test Back Door
ManaCost:4
Types:Artifact
S:Mode$ ReduceCost | EffectZone$ Battlefield | ValidCard$ Card.Creature | Activator$ You | Type$ Spell | OnlyFirstSpell$ True | Amount$ 2 | Description$ Text.
S:Mode$ CastWithFlash | ValidCard$ Creature | ValidSA$ Spell | Caster$ You | CheckSVar$ Count | SVarCompare$ EQ0 | Secondary$ True | Description$ Text.
SVar:Count:Count$ThisTurnCast_Creature.YouCtrl
Oracle:The first creature spell you cast each turn costs {2} less to cast and can be cast as though it had flash.";
const FOX: &str = "Name:Test Dusk Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/1\nOracle:";
const STOP: &str = "Name:Test Exit\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Bloom\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ART: &str = "Name:Test Ring\nManaCost:0\nTypes:Artifact\nOracle:";
const SPELL: &str = "Test Dusk Fox";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PERMIT, FOX, STOP, GIFT, ART], &[]),
        1302,
    );
    sc.turn(A, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.cards(p, Hand, &[SPELL, "Test Ring"]);
    }
    sc.card(A, Battlefield, "Test Back Door");
    sc.cards(A, Hand, &[SPELL, "Test Bloom"]);
    sc.card(B, Hand, "Test Exit");
    sc
}
#[test]
fn a_countered_spell_used_the_permission_and_price_until_the_next_turn() {
    let mut s = Script::new(scene().build());
    let text =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Back Door").unwrap())).join(" ");
    assert!(
        text.contains("The first creature spell you cast each turn costs {2} less")
            && text.contains(
                "Each turn, you may cast your first creature spell as though it had flash."
            ),
        "{text}"
    );
    assert!(!s.can_cast("Test Ring"));
    s.cast("Test Bloom")
        .pay()
        .pass_all()
        .cast(SPELL)
        .pay()
        .pass()
        .cast("Test Exit")
        .target(SPELL)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, SPELL).is_some());
    assert!(!s.can_cast(SPELL));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        for _ in 0..35 {
            if g.st.turn.active == B && g.st.turn.step == Step::Upkeep {
                break;
            }
            g.pass();
        }
        assert_eq!(g.st.turn.active, B);
        assert!(!g.can_cast(SPELL));
        g.pass().cast(SPELL).pay().pass_all();
        assert!(g.find(A, Battlefield, SPELL).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn mana_for_a_second_creature_cannot_buy_the_lapsed_permission() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    s.cast(SPELL).pay().pass_all();
    assert!(!s.can_cast(SPELL));
}
#[test]
fn the_oracle_check_rejects_unrestricted_or_mismatched_flash() {
    for bad in [
        PERMIT.replace(" | CheckSVar$ Count | SVarCompare$ EQ0", ""),
        PERMIT.replace(
            "Count$ThisTurnCast_Creature.YouCtrl",
            "Count$ThisTurnCast_Artifact.YouCtrl",
        ),
        PERMIT.replace("SVarCompare$ EQ0", "SVarCompare$ GT0"),
        PERMIT.replace("Caster$ You", "Caster$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
