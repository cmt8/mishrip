//! D-1606. See docs/rules-notes/d1606-first-enchanted-tokens.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const AURA:&str="Name:Test Wandering Reflection
ManaCost:0
Types:Enchantment Aura
K:Enchant:Creature.YouCtrl,Artifact.YouCtrl:artifact or creature you control
R:Event$ CreateToken | ActiveZones$ Battlefield | CheckSVar$ Earlier | SVarCompare$ EQ0 | ValidPlayer$ You | Optional$ True | Layer$ Copy | ReplaceWith$ Pair | Description$ Text.
SVar:Pair:DB$ ReplaceToken | Type$ ReplaceToken | ValidChoices$ Card.EnchantedBy | TokenScript$ Chosen
SVar:Earlier:Count$ThisTurnEntered_Battlefield_Card.tokenCreated+YouOwn
Oracle:Text.";
const TOOL: &str = "Name:Test Signal Bell\nManaCost:1\nTypes:Artifact\nOracle:";
const BUG: &str = "Name:Test Fire Bug\nManaCost:1\nTypes:Creature Insect\nPT:1/2\nOracle:";
const TWO: &str = "Name:Test Ribbons\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_ribbon | TokenAmount$ 2 | TokenOwner$ You | TokenTapped$ True | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const RIBBON: &str = "Name:Test Ribbon\nManaCost:no cost\nTypes:Artifact\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[AURA, TOOL, BUG, TWO, REMOVE], &[("test_ribbon", RIBBON)]),
        1606,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Wandering Reflection",
            "Test Ribbons",
            "Test Ribbons",
            "Test Dust",
        ],
    );
    sc
}
fn made(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token && chars(&s.st, id).name == name)
        .collect()
}
#[test]
fn enchant_a_noncreature_artifact_or_creature_you_control() {
    for name in ["Test Signal Bell", "Test Fire Bug"] {
        let mut sc = scene();
        let host = sc.card(A, Battlefield, name);
        if name == "Test Fire Bug" {
            sc.counters(host, CounterKind::PlusOne, 2);
        }
        let theirs = sc.card(B, Battlefield, name);
        let mut s = Script::new(sc.build());
        s.cast("Test Wandering Reflection");
        assert!(!s.has(|_,o|matches!(o,OptionDesc::Target{target:engine_core::stack::Target::Object(id)}if *id==theirs)));
        s.target_object(host).pay().pass_all();
        let aura = s.find(A, Battlefield, "Test Wandering Reflection").unwrap();
        assert!(
            rules_text(s.st.card_def(aura))
                .join(" ")
                .contains("copies of enchanted permanent")
        );
        s.cast("Test Ribbons").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::CopyEnchantedInstead);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick("copy host", |_, o| *o == OptionDesc::Card { card: host });
            let copies = made(g, name);
            assert_eq!(copies.len(), 2);
            for id in copies {
                assert!(g.st.object(id).tapped);
                assert_eq!(
                    chars(&g.st, id).power,
                    (name == "Test Fire Bug").then_some(1)
                );
            }
            g.cast("Test Ribbons").pay().pass_all();
            assert_eq!(made(g, "Test Ribbon").len(), 2);
            assert_eq!(made(g, name).len(), 2);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn declining_or_losing_the_enchanted_permanent_keeps_the_original_tokens() {
    for remove in [true, false] {
        let mut sc = scene();
        let host = sc.card(A, Battlefield, "Test Signal Bell");
        let mut s = Script::new(sc.build());
        s.cast("Test Wandering Reflection")
            .target_object(host)
            .pay()
            .pass_all();
        s.cast("Test Ribbons").pay();
        if remove {
            s.cast("Test Dust").target_object(host).pay().pass_all();
            assert!(s.find(A, Graveyard, "Test Wandering Reflection").is_some());
        }
        s.pass_all();
        if !remove {
            s.pick("keep the original", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(made(&s, "Test Ribbon").len(), 2);
        s.cast("Test Ribbons").pay().pass_all();
        assert_eq!(made(&s, "Test Ribbon").len(), 4);
    }
}
#[test]
fn reject_nonpermanent_models_different_conditions_and_extra_instructions() {
    for bad in [
        AURA.replace("Creature.YouCtrl,Artifact.YouCtrl", "Player"),
        AURA.replace("Card.EnchantedBy", "Card.EquippedBy"),
        AURA.replace("YouOwn", "YouCtrl"),
        AURA.replace("EQ0", "EQ1"),
        AURA.replace("Optional$ True", "Optional$ False"),
        AURA.replace(
            "TokenScript$ Chosen",
            "TokenScript$ Chosen | TokenTapped$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
