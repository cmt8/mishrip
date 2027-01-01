//! D-1621. Life loss during an untargeted mana ability.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId,
    mana::ManaType::Blue,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LAMP: &str = "Name:Test Dim Lamp\nManaCost:2\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ Any | SubAbility$ Fee | SpellDescription$ Text.\n\
SVar:Fee:DB$ LoseLife | LifeAmount$ 1 | Defined$ Player\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ X | SVarCompare$ LE9 | Execute$ Awaken | TriggerDescription$ Text.\n\
SVar:Awaken:DB$ SetState | Defined$ Self | Mode$ Transform\n\
SVar:X:PlayerCountPlayers$HighestLifeTotal\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test Lit Lamp\nManaCost:no cost\nTypes:Creature Spirit\nPT:1/3\nOracle:";
const ROAD: &str = "Name:Test City Road\nManaCost:no cost\nTypes:Land\nK:Ascend\n\
A:AB$ Mana | Cost$ T | Produced$ Combo U G R | SubAbility$ Fee | SpellDescription$ Text.\n\
SVar:Fee:DB$ LoseLife | LifeAmount$ X | Defined$ You\nSVar:X:Count$Blessing.0.1\nOracle:Ascend\\nText.";
const LIMIT: &str = "Name:Test Dim Lock\nManaCost:1\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Dim Book\nManaCost:1\nTypes:Artifact\nT:Mode$ LifeLost | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Study | TriggerDescription$ Text.\nSVar:Study:DB$ Draw | NumCards$ 1\nOracle:Text.";
const SPELL: &str = "Name:Test Dim Bat\nManaCost:U\nTypes:Creature Bat\nPT:1/1\nOracle:";
const PAY: &str = "Name:Test Dim Debt\nManaCost:U\nTypes:Instant\nA:SP$ Draw | Cost$ U PayLife<2> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RAISE: &str = "Name:Test Dim Boost\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LAMP, ROAD, LIMIT, WATCH, SPELL, PAY, RAISE], &[]),
        1621,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn each_player_loses_life_during_casting_and_triggers_wait() {
    let mut sc = setup();
    let lamp = sc.card(A, Battlefield, "Test Dim Lamp");
    sc.card(A, Hand, "Test Dim Bat");
    sc.card(B, Battlefield, "Test Dim Book");
    sc.cards(C, Battlefield, &["Test Dim Book", "Test Dim Lock"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(lamp)).join(" ").to_lowercase();
    assert!(text.contains("each player loses 1 life"), "{text}");
    s.cast("Test Dim Bat");
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.tap("Test Dim Lamp", Blue).pay();
        assert_eq!([A, B, C].map(|p| game.st.player(p).life), [39, 39, 40]);
        assert_eq!(game.st.stack.len(), 2);
        game.pass_all();
        assert!(game.find(B, Hand, "Forest").is_some());
        assert!(game.find(C, Hand, "Forest").is_none());
        game.pass_all();
        assert!(game.find(A, Battlefield, "Test Dim Bat").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn all_players_must_still_meet_the_threshold_at_resolution() {
    for (high, respond) in [(true, false), (false, true), (false, false)] {
        let mut sc = setup();
        sc.turn(C, Step::End);
        sc.card(A, Battlefield, "Test Dim Lamp");
        sc.card(A, Hand, "Test Dim Boost");
        for p in [A, B, C] {
            sc.life(p, if high && p == B { 10 } else { 9 });
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.stack.len(), usize::from(!high));
        if respond {
            s.cast("Test Dim Boost").pay().pass_all();
        }
        if !high {
            s.pass_all();
        }
        assert_eq!(
            s.find(A, Battlefield, "Test Lit Lamp").is_some(),
            !high && !respond
        );
    }
}

#[test]
fn reserve_the_loss_before_later_payments_until_blessed() {
    for (source, blessed) in [
        ("Test Dim Lamp", false),
        ("Test City Road", false),
        ("Test City Road", true),
    ] {
        let mut sc = setup();
        let id = sc.card(A, Battlefield, source);
        if blessed {
            sc.cards(A, Battlefield, &["Forest"; 9]);
        }
        sc.life(A, 2);
        sc.card(A, Hand, "Test Dim Debt");
        let mut s = Script::new(sc.build());
        if source == "Test City Road" {
            let text = rules_text(s.st.card_def(id)).join(" ");
            assert!(text.contains("don't have the city's blessing"), "{text}");
        }
        assert_eq!(s.st.player(A).citys_blessing, blessed);
        assert_eq!(s.can_cast("Test Dim Debt"), blessed);
        s.tap(source, Blue);
        assert_eq!(s.st.player(A).life, if blessed { 2 } else { 1 });
        assert_eq!(
            s.st.player(B).life,
            if source == "Test Dim Lamp" { 39 } else { 40 }
        );
    }
}

#[test]
fn reject_targeted_or_unbounded_penalties() {
    for bad in [
        LAMP.replace("Defined$ Player", "ValidTgts$ Player"),
        ROAD.replace("Blessing.0.1", "Blessing.2.1"),
        ROAD.replace("Defined$ You", "Defined$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
