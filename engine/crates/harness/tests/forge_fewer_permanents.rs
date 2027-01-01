//! D-2493. CR 608.2h, 613.1, 715.2b, 715.4, 800.4.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const STORY: &str = "Name:Test Lake Tale\nManaCost:1\nTypes:Enchantment Saga\n\
K:Chapter:3:Gather,Pay,Reward\n\
SVar:Gather:DB$ Token | TokenScript$ test_lake_lizard | TokenAmount$ X | SpellDescription$ Text.\n\
SVar:X:PlayerCountOpponents$Amount\n\
SVar:Pay:DB$ Sacrifice | Defined$ Opponent | SacValid$ Creature | SpellDescription$ Text.\n\
SVar:Reward:DB$ Draw | NumCards$ RewardCount | NumCardsDesc$ thirty cards | SpellDescription$ Text.\n\
SVar:RewardCount:PlayerCountOpponents$HasPropertyhasFewerCreaturesInPlayThanYou/Times.2\nOracle:Text.";
const LIZARD: &str =
    "Name:Test Lake Lizard\nManaCost:no cost\nColors:green\nTypes:Creature Lizard\nPT:1/1\nOracle:";
const GUIDE: &str = "Name:Test Lake Guide\nManaCost:0\nTypes:Creature Elf\nPT:1/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:DB$ Draw | Defined$ You | NumCards$ N\n\
SVar:N:PlayerCountOpponents$HasPropertyhasFewerCreaturesInPlayThanYou\nOracle:Text.";
const FALL: &str = "Name:Test Lake Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CLAIM: &str = "Name:Test Lake Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(step: Step) -> Scenario {
    let lands = GUIDE
        .replace("Lake Guide", "Lake Reader")
        .replace("hasFewerCreatures", "hasFewerLands");
    let mut sc = Scenario::new(
        GameConfig::free_for_all(4),
        forge_test_catalog(
            &[STORY, GUIDE, &lands, FALL, CLAIM],
            &[("test_lake_lizard", LIZARD)],
        ),
        2493,
    );
    sc.turn(A, step);
    for p in [A, B, C, D] {
        sc.library(p, "Island", 12);
    }
    sc
}
#[test]
fn count_once_after_responses_then_draw_the_multiplied_total() {
    for seize in [false, true] {
        let mut sc = scene(Step::Draw);
        let saga = sc.card(A, Battlefield, "Test Lake Tale");
        sc.counters(saga, CounterKind::LORE, 2);
        let creatures = sc.cards(A, Battlefield, &["Test Lake Guide"; 2]);
        sc.card(C, Battlefield, "Test Lake Guide");
        sc.cards(D, Battlefield, &["Test Lake Guide"; 2]);
        sc.card(B, Hand, "Test Lake Claim");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(saga)).join(" ");
        assert!(
            text.contains("opponents who control fewer creatures than you"),
            "{text}"
        );
        s.pass_all();
        assert_eq!((s.st.turn.step, s.st.stack.len()), (Step::PrecombatMain, 1));
        let before = s.st.player(A).drawn_this_turn;
        if seize {
            s.pass()
                .cast("Test Lake Claim")
                .target_object(creatures[1])
                .pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            // 2/0/1/2 before the control change, 1/1/1/2 after.
            assert_eq!(
                g.st.player(A).drawn_this_turn - before,
                if seize { 0 } else { 4 }
            );
            assert!(g.find(A, Graveyard, "Test Lake Tale").is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn count_the_source_only_if_present_and_skip_eliminated_opponents() {
    for kill in [false, true] {
        let mut sc = scene(Step::PostcombatMain);
        sc.card(A, Hand, "Test Lake Guide");
        sc.card(B, Hand, "Test Lake Fall");
        sc.card(C, Battlefield, "Test Lake Guide");
        sc.life(D, 0);
        let mut s = Script::new(sc.build());
        assert!(s.st.player(D).has_lost);
        s.cast("Test Lake Guide").pass_all();
        if kill {
            let guide = s.find(A, Battlefield, "Test Lake Guide").unwrap();
            s.pass()
                .cast("Test Lake Fall")
                .target_object(guide)
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, u32::from(!kill));
    }
}
#[test]
fn compare_lands_independently_of_creatures() {
    let mut sc = scene(Step::PostcombatMain);
    sc.card(A, Hand, "Test Lake Reader");
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Battlefield, "Forest");
    sc.cards(C, Battlefield, &["Test Lake Guide"; 3]);
    let mut s = Script::new(sc.build());
    s.cast("Test Lake Reader").pass_all().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
}
#[test]
fn unsupported_comparisons_and_multipliers_remain_blocked() {
    assert!(forge_test_blockers(GUIDE).is_empty());
    for bad in [
        GUIDE.replace("hasFewer", "hasMore"),
        GUIDE.replace("CreaturesInPlay", "CreaturesInGraveyard"),
        GUIDE.replace("InPlayThanYou", "InPlayThanYou/Times.Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
