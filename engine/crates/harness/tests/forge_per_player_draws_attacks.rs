//! D-1181. Each player has a different draw history and different attackers.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WHEEL: &str = "Name:Test Autumn Wind\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Return | SpellDescription$ Text.\n\
 SVar:Return:DB$ ChangeZoneAll | Defined$ Player.IsRemembered | Origin$ Hand | Destination$ Library | LibraryPosition$ -1 | RememberChanged$ True | Shuffle$ True | SubAbility$ Open\n\
 SVar:Open:DB$ Draw | NumCards$ Size | Defined$ Player.IsRemembered | SubAbility$ Burn\n\
 SVar:Burn:DB$ DealDamage | Defined$ Player.Opponent+IsRemembered | NumDmg$ Drawn | ConditionPresent$ Artifact.YouCtrl | ConditionCompare$ GE3 | StackDescription$ None | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:Size:Remembered$Amount\nSVar:Drawn:PlayerCountRemembered$CardsDrawn\nOracle:Text.";
const FEAST: &str = "Name:Test Autumn Gift\nManaCost:0\nTypes:Instant\nA:SP$ Draw | ValidTgts$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Autumn Hunt\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Hunt | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Hunt:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Harm\n\
 SVar:Harm:DB$ LoseLife | Defined$ Player.IsRemembered | LifeAmount$ Count\n\
 SVar:Count:Count$Valid Creature.attacking RememberedPlayer\nOracle:Text.";
const FOX: &str = "Name:Test Autumn Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";
const WALKER: &str = "Name:Test Autumn Sage\nManaCost:2\nTypes:Planeswalker Jace\nLoyalty:4\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DESTROY: &str = "Name:Test Autumn Frost\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WHEEL, FEAST, WATCH, FOX, WALKER, DESTROY], &[]),
        1181,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc
}
#[test]
fn all_replace_hands_then_only_opponents_take_damage_for_draws_this_turn() {
    for artifacts in [2, 3] {
        let mut sc = scene(Step::PrecombatMain);
        for _ in 0..artifacts {
            sc.card(A, Battlefield, "Test Autumn Hunt");
        }
        sc.cards(A, Hand, &["Test Autumn Gift", "Test Autumn Wind", "Forest"]);
        sc.card(B, Hand, "Forest");
        sc.cards(C, Hand, &["Forest"; 2]);
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Hand, "Test Autumn Wind").unwrap())).join(" ");
        assert!(
            text.contains("each opponent") && text.contains("cards that player drew this turn"),
            "{text}"
        );
        s.cast("Test Autumn Gift")
            .target_player(B)
            .pass_all()
            .cast("Test Autumn Wind");
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut saved] {
            t.pass_all();
            for (p, hand, damage) in [(A, 1, 0), (B, 3, 5), (C, 2, 2)] {
                assert_eq!(t.st.zones.list(Hand, p).len(), hand);
                assert_eq!(
                    t.st.player(p).life,
                    40 - if artifacts == 3 { damage } else { 0 }
                );
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn count_only_creatures_still_attacking_each_opponent_on_resolution() {
    let mut sc = scene(Step::BeginningOfCombat);
    let artifact = sc.card(A, Battlefield, "Test Autumn Hunt");
    let walker = sc.card(C, Battlefield, "Test Autumn Sage");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    sc.card(A, Hand, "Test Autumn Frost");
    let attackers =
        [B, B, C, C].map(|defender| (sc.card(A, Battlefield, "Test Autumn Fox"), defender));
    let last = sc.card(A, Battlefield, "Test Autumn Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(artifact)).join(" ");
    assert!(text.contains("creatures attacking that player"), "{text}");
    s.pass_all();
    for (attacker, defender) in attackers {
        s.pick("attack player", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    s.pick("attack walker", |_, o| {
        *o == OptionDesc::AttackPlaneswalker {
            attacker: last,
            planeswalker: walker,
        }
    });
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Autumn Frost")
        .target_object(attackers[2].0)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(C).life, 39);
}
#[test]
fn reject_independent_recipient_different_history_and_mixed_destinations() {
    for bad in [
        WHEEL.replace("Player.Opponent+IsRemembered", "Player.Opponent"),
        WHEEL.replace("CardsDrawn", "CardsDrawnLastTurn"),
        WATCH.replace(
            "attacking RememberedPlayer",
            "attacking RememberedPlayer+Tapped",
        ),
        WATCH.replace(
            "attacking RememberedPlayer",
            "attacking RememberedPlayerOrWalker",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
