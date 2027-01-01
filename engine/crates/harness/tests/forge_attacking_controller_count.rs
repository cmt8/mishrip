//! D-2125. A count relative to each controller, not each defender.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOG: &str = "Name:Test Forest Cloud\nManaCost:2\nTypes:Instant\n\
A:SP$ Fog | ConditionManaSpent$ G | SubAbility$ Players | SpellDescription$ Text.\n\
SVar:Players:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Price\n\
SVar:Price:DB$ LoseLife | LifeAmount$ N | Defined$ Remembered | ConditionManaSpent$ R\n\
SVar:N:PlayerCountRemembered$Valid Creature.YouCtrl+attacking\nOracle:Text.";
const CAT: &str = "Name:Test Amber Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/2\nOracle:";
const KILL: &str = "Name:Test Ambush\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Far Cloud\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn attack(lands: [&str; 2]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOG, CAT, KILL, COPY], &[]),
        2125,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(C, Battlefield, &lands);
    sc.cards(
        C,
        Hand,
        &["Test Forest Cloud", "Test Ambush", "Test Far Cloud"],
    );
    let attacks = [B, C].map(|defender| (sc.card(A, Battlefield, "Test Amber Cat"), defender));
    let mut s = Script::new(sc.build());
    s.pass_all();
    for (attacker, defender) in attacks {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    s.pass().pass().cast("Test Forest Cloud").pay();
    s
}
#[test]
fn independent_mana_checks_count_both_attackers_for_their_controller_only() {
    for (lands, prevent, lose) in [
        (["Forest", "Mountain"], true, true),
        (["Mountain", "Mountain"], false, true),
        (["Forest", "Island"], true, false),
        (["Island", "Island"], false, false),
    ] {
        let mut s = attack(lands);
        s.pass_all();
        assert_eq!(s.st.player(A).life, if lose { 38 } else { 40 });
        for _ in 0..25 {
            if s.st.turn.step == Step::EndOfCombat {
                break;
            }
            assert_eq!(s.kind(), ChoiceKind::Priority);
            s.pass();
        }
        assert_eq!(s.st.turn.step, Step::EndOfCombat);
        for p in [B, C] {
            assert_eq!(s.st.player(p).life, if prevent { 40 } else { 38 });
        }
    }
}
#[test]
fn cr_608_2h_skip_departed_attackers_and_a_spell_copy_has_no_spent_mana() {
    let mut s = attack(["Mountain", "Forest"]);
    s.cast("Test Far Cloud")
        .target("Test Forest Cloud")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 40);
    let first = s.find(A, Battlefield, "Test Amber Cat").unwrap();
    s.pass()
        .pass()
        .cast("Test Ambush")
        .target_object(first)
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.player(A).life, 39);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn ambiguous_mixed_player_counts_remain_blocked() {
    for bad in [
        FOG.replace("Creature.YouCtrl+attacking", "Creature.OppCtrl+attacking"),
        FOG.replace("YouCtrl+attacking", "YouCtrl+attacking You"),
        FOG.replace("Defined$ Remembered", "Defined$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
