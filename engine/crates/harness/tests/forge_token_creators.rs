//! D-1451. Check the battlefield once per creation instruction.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const BEAST: (&str, &str) = (
    "g_3_3_test_beast",
    "Name:Test Dune Token\nManaCost:no cost\nColors:green\nTypes:Creature Beast\nPT:3/3\nOracle:",
);
const WIND:&str="Name:Test Dune Wind
ManaCost:0
Types:Sorcery
A:SP$ Token | TokenOwner$ Player.controlsEnchantment,controlsArtifact | TokenScript$ g_3_3_test_beast | SubAbility$ End | SpellDescription$ Text.
SVar:End:DB$ DestroyAll | ValidCards$ Artifact,Enchantment
Oracle:Each player who controls an artifact or enchantment creates a 3/3 green Beast creature token. Then destroy all artifacts and enchantments.";
const FEAST:&str="Name:Test Dune Feast
ManaCost:0
Types:Creature Human
PT:1/1
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Token | TriggerDescription$ Text.
SVar:Token:DB$ Token | TokenScript$ g_3_3_test_beast | TokenOwner$ Player.controlsCreature_EQN
SVar:N:PlayerCountPlayers$LowestValid Creature.YouCtrl
Oracle:At the beginning of your end step, each player who controls the fewest creatures creates a 3/3 green Beast creature token.";
const ORB: &str = "Name:Test Dune Orb\nManaCost:0\nTypes:Artifact\nOracle:";
const BOTH: &str = "Name:Test Dune Sign\nManaCost:0\nTypes:Enchantment Artifact\nOracle:";
const MOUSE: &str = "Name:Test Dune Mouse\nManaCost:0\nTypes:Creature Mouse\nPT:1/1\nOracle:";
const EXTRA: &str = "Name:Test Dune Moon\nManaCost:0\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const TAKE: &str = "Name:Test Dune Switch\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Gain control of target artifact.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[FEAST, WIND, ORB, BOTH, MOUSE, EXTRA, TAKE], &[BEAST]),
        1451,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 6);
    }
    sc
}
fn tokens(s: &Script) -> Vec<PlayerId> {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.name(id) == "Test Dune Token")
        .map(|&id| {
            let who = chars(&s.st, id).controller;
            assert_eq!(s.st.object(id).owner, who);
            who
        })
        .collect()
}
#[test]
fn one_creation_per_player_then_destroy_the_qualifying_permanents() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Dune Moon");
    sc.cards(C, Battlefield, &["Test Dune Orb", "Test Dune Sign"]);
    let orb = sc.card(D, Battlefield, "Test Dune Orb");
    sc.cards(A, Hand, &["Test Dune Wind", "Test Dune Switch"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Dune Wind").unwrap())).join(" ");
    assert!(
        text.contains("each player who controls an artifact or enchantment creates")
            || text.contains("Each player who controls an artifact or enchantment creates"),
        "{text}"
    );
    s.cast("Test Dune Wind")
        .pay()
        .cast("Test Dune Switch")
        .target_object(orb)
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(tokens(g), [A, B, B, C]);
        assert_eq!(g.st.zones.battlefield.len(), 4);
        assert!(g.find(D, Graveyard, "Test Dune Orb").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(s.events[mark..], saved.events);
}
#[test]
fn tie_for_least_includes_zero_and_is_measured_before_creating_tokens() {
    for (counts, expected) in [
        ([0, 0, 2], vec![B, C]),
        ([1, 1, 1], vec![A, B, C, D]),
        ([2, 3, 4], vec![A]),
    ] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Dune Feast");
        for (p, n) in [B, C, D].into_iter().zip(counts) {
            for _ in 0..n {
                sc.card(p, Battlefield, "Test Dune Mouse");
            }
        }
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        assert_eq!(tokens(&s), expected);
    }
}
#[test]
fn unsupported_comparisons_remain_blocked_even_with_a_known_token() {
    for card in [
        FEAST.replace("LowestValid", "HighestValid"),
        FEAST.replace("Creature.YouCtrl", "Land.YouCtrl"),
        FEAST.replace("Creature_EQN", "Creature_GEN"),
        WIND.replace("controlsArtifact", "controlsLand"),
    ] {
        let lib = card_db::forge::Library::build(
            &[("test".into(), card)],
            &[(BEAST.0.into(), BEAST.1.into())],
            None,
        );
        assert_eq!(lib.unreadable, 0);
        assert!(lib.blocked_tokens.is_empty());
        assert!(!lib.blocked.is_empty());
    }
}
