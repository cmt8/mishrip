//! D-2173. See docs/rules-notes/d2173-enchanted-player-draw.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const AURA: &str = "Name:Test Book Bond\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Player\n\
T:Mode$ Drawn | ValidCard$ Card.OwnedBy Player.EnchantedBy | TriggerZones$ Battlefield | Execute$ Loss | TriggerDescription$ Text.\n\
SVar:Loss:DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 1 | SubAbility$ Gain\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Enchant player\\nText.";
const BOOK: &str = "Name:Test Book Pair\nManaCost:0\nTypes:Instant\nA:SP$ Draw | ValidTgts$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Book Fire\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Book Stop\nManaCost:1\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Book Echo\nManaCost:1\nTypes:Artifact\nS:Mode$ Panharmonicon | ValidMode$ Drawn | ValidCard$ Permanent.YouCtrl | Description$ Text.\nOracle:Text.";
fn scene(attached: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[AURA, BOOK, BREAK, LOCK, EXTRA], &[]),
        2173,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    let aura = sc.card(A, Battlefield, "Test Book Bond");
    sc.attach_to_player(aura, attached);
    sc.cards(A, Hand, &["Test Book Pair", "Test Book Fire"]);
    sc
}
fn draw(g: &mut Script, p: PlayerId) {
    g.cast("Test Book Pair").target_player(p).pass_all();
    while g.kind() == ChoiceKind::OrderTriggers {
        let n = g.options().len();
        g.respond(Response::Order((0..n).collect()));
    }
}
#[test]
fn cr_113_7a_and_121_2_each_draw_tracks_the_enchanted_player_after_the_aura_leaves() {
    for attached in [A, B] {
        let mut s = Script::new(scene(attached).build());
        let aura = s.find(A, Battlefield, "Test Book Bond").unwrap();
        let text = rules_text(s.st.card_def(aura)).join(" ");
        assert!(text.contains("enchanted player draws a card"), "{text}");
        draw(&mut s, attached);
        assert_eq!(s.st.stack.len(), 2);
        s.cast("Test Book Fire").target_object(aura).pass_all();
        assert!(s.find(A, Graveyard, "Test Book Bond").is_some());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all().pass_all();
            assert_eq!(g.st.player(attached).life_lost_this_turn, 2);
            assert_eq!(g.st.player(A).life_gained_this_turn, 2);
            assert_eq!(g.st.player(A).life, if attached == A { 40 } else { 42 });
            assert_eq!(g.st.player(C).life, 40);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_603_2c_only_actual_draws_by_the_attached_player_trigger() {
    for (player, extra, n) in [(C, false, 0), (B, false, 1), (B, true, 2)] {
        let mut sc = scene(B);
        sc.card(A, Battlefield, "Test Book Stop");
        if extra {
            sc.card(A, Battlefield, "Test Book Echo");
        }
        let mut s = Script::new(sc.build());
        draw(&mut s, player);
        assert_eq!(s.st.zones.hands[player.index()].len(), 1);
        assert_eq!(s.st.stack.len(), n);
    }
}
#[test]
fn require_a_player_aura_and_preserve_other_draw_filters() {
    for bad in [
        AURA.replace("Enchant:Player", "Enchant:Creature"),
        AURA.replace("Player.EnchantedBy", "Player.EnchantedBy+Other"),
        AURA.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        AURA.replace(
            "TriggerZones$ Battlefield",
            "TriggerZones$ Battlefield | ValidPlayer$ You",
        ),
        AURA.replace(
            "TriggerZones$ Battlefield",
            "TriggerZones$ Battlefield | Number$ 2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
