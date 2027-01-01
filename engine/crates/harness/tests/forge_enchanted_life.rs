//! D-1103. Live life restrictions and recorded damage recipients.
use card_model::{PlayerRule, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const AURA: &str = "Name:Test Crimson Ledger\nManaCost:2 B\nTypes:Enchantment Aura\nK:Enchant:Player\n\
S:Mode$ CantGainLife | ValidPlayer$ Player.EnchantedBy | Description$ Text.\n\
T:Mode$ DamageDoneOnce | ValidTarget$ Player.EnchantedBy | TriggerZones$ Battlefield | Execute$ Loss | TriggerDescription$ Text.\n\
SVar:Loss:DB$ LoseLife | Defined$ TriggeredTarget | LifeAmount$ N\n\
SVar:N:TriggeredTarget$LifeTotal/HalfUp\nOracle:Text.";
const STRIKE: &str = "Name:Test Ledger Mark\nManaCost:0\nTypes:Instant\n\
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const MEND: &str = "Name:Test Ledger Mending\nManaCost:0\nTypes:Instant\n\
A:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Tear Page\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const PREVENT: &str = "Name:Test Ledger Ward\nManaCost:0\nTypes:Instant\n\
A:SP$ PreventDamage | ValidTgts$ Any | Amount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const OWL: &str = "Name:Test Ledger Owl\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nOracle:";

fn board() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[AURA, STRIKE, MEND, BREAK, PREVENT, OWL], &[]),
        1103,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let aura = sc.card(C, Battlefield, "Test Crimson Ledger");
    sc.attach_to_player(aura, B);
    sc.cards(
        A,
        Hand,
        &[
            "Test Ledger Mark",
            "Test Tear Page",
            "Test Ledger Ward",
            "Test Ledger Mending",
            "Test Ledger Mending",
        ],
    );
    (sc, aura)
}
fn restricted(s: &Script, p: PlayerId) -> bool {
    player_view(&s.st, A).players[p.index()]
        .rules
        .iter()
        .any(|r| matches!(r, PlayerRule::CantChangeLife { gain: true, .. }))
}

#[test]
fn a_departed_aura_stops_preventing_life_gain_but_the_trigger_uses_the_victims_current_life() {
    let (sc, aura) = board();
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        text.contains("Enchanted player can't gain life")
            && text.contains("Whenever enchanted player is dealt damage")
            && text.contains("loses half their life, rounded up"),
        "{text}"
    );
    assert!(!restricted(&s, A) && restricted(&s, B) && !restricted(&s, C));
    s.cast("Test Ledger Mending").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 40);
    s.cast("Test Ledger Mark").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, C);
    s.cast("Test Tear Page").target_object(aura).pass_all();
    assert!(!restricted(&s, B));
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.cast("Test Ledger Mending").target_player(B).pass_all();
        assert_eq!(game.st.player(B).life, 41);
        game.pass_all();
        assert_eq!(game.st.player(B).life, 20);
        assert!(game.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn neither_damage_to_another_player_nor_fully_prevented_damage_triggers() {
    for player in [B, C] {
        let (sc, _) = board();
        let mut s = Script::new(sc.build());
        if player == B {
            s.cast("Test Ledger Ward").target_player(B).pass_all();
        }
        s.cast("Test Ledger Mark").target_player(player).pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(B).life, 40);
        s.cast("Test Ledger Mending").target_player(C).pass_all();
        assert_eq!(s.st.player(C).life, if player == C { 41 } else { 44 });
    }
}

#[test]
fn simultaneous_damage_to_the_enchanted_player_produces_one_trigger() {
    let (mut sc, _) = board();
    let ids = sc.cards(A, Battlefield, &["Test Ledger Owl"; 3]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    for (attacker, defender) in ids.into_iter().zip([B, B, C]) {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    for _ in 0..12 {
        if !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            k => panic!("unexpected {k:?}"),
        };
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (36, 38));
    s.pass_all();
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (18, 38));
}

#[test]
fn both_the_static_rule_and_the_trigger_need_a_player_aura() {
    for bad in [
        AURA.replace("Enchant:Player", "Enchant:Creature"),
        AURA.replace("ValidTarget$ Player.EnchantedBy", "ValidTarget$ Creature"),
        AURA.replace(
            "ValidPlayer$ Player.EnchantedBy",
            "ValidPlayer$ Player.EnchantedBy+Other",
        ),
        AURA.replace("DamageDoneOnce", "DamageDealtOnce"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
