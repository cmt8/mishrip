//! D-2486. CR 111.7, 400.7, 608.2b-c, 608.2i, 700.4 and 702.12b.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CUT: &str = "Name:Test Frost Cut\nManaCost:2 B\nTypes:Instant\nK:Freerunning:B\n\
A:SP$ Destroy | ValidTgts$ Creature | RememberDestroyed$ True | SubAbility$ Learn | SpellDescription$ Text.\n\
SVar:Learn:DB$ Draw | ConditionCheckSVar$ Earlier | SubAbility$ Clear\n\
SVar:Earlier:Count$ThisTurnEntered_Graveyard_from_Battlefield_Creature.!IsRemembered\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Freerunning {B}\\nIf another creature died this turn, learn.";
const RAT: &str = "Name:Test Frost Rat\nManaCost:1\nTypes:Creature Rat\nPT:2/2\nOracle:";
const WOLF: &str = "Name:Test Frost Wolf\nManaCost:2\nTypes:Creature Wolf\nK:Indestructible\nPT:2/2\nOracle:Indestructible";
const KILL: &str = "Name:Test Frost Bite\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RAISE: &str = "Name:Test Frost Call\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const ASH: &str = "Name:Test Frost Ash\nManaCost:1\nTypes:Creature Spirit\nPT:1/1\n\
R:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Replace | Description$ Text.\n\
SVar:Replace:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Exile it instead.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CUT, RAT, WOLF, KILL, RAISE, ASH], &[]),
        2486,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Swamp"; 3]);
    let spell = sc.card(A, Hand, "Test Frost Cut");
    sc.cards(A, Hand, &["Test Frost Bite", "Test Frost Call"]);
    let words = rules_text(sc.st.card_def(spell)).join(" ");
    assert!(
        words.contains("Freerunning {B}")
            && words
                .to_lowercase()
                .contains("if another creature died this turn"),
        "{words}"
    );
    sc
}

#[test]
fn no_draw_for_the_target_itself_or_another_card_exiled_instead() {
    for exile in [false, true] {
        let mut sc = scene();
        let victim = sc.card(B, Battlefield, "Test Frost Rat");
        let ash = sc.card(B, Battlefield, "Test Frost Ash");
        let mut s = Script::new(sc.build());
        if exile {
            s.cast("Test Frost Bite").target_object(ash).pass_all();
            assert!(s.find(B, Exile, "Test Frost Ash").is_some());
        }
        s.cast("Test Frost Cut")
            .target_object(victim)
            .pay()
            .pass_all();
        assert!(s.find(B, Graveyard, "Test Frost Rat").is_some());
        assert_eq!(s.st.player(A).drawn_this_turn, 0);
    }
}

#[test]
fn token_death_in_response_still_counts_against_an_indestructible_creature() {
    let mut sc = scene();
    let wolf = sc.card(B, Battlefield, "Test Frost Wolf");
    let token = sc.card(B, Battlefield, "Test Frost Rat");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Cut")
        .target_object(wolf)
        .pay()
        .cast("Test Frost Bite")
        .target_object(token)
        .pass_all();
    assert!(s.find(B, Graveyard, "Test Frost Rat").is_none());
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.st.object(wolf).zone, Battlefield);
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}

#[test]
fn the_same_cards_prior_incarnation_is_another_creature() {
    let mut sc = scene();
    let rat = sc.card(A, Battlefield, "Test Frost Rat");
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Bite")
        .target_object(rat)
        .pass_all()
        .cast("Test Frost Call")
        .target("Test Frost Rat")
        .pass_all();
    let returned = s.find(A, Battlefield, "Test Frost Rat").unwrap();
    assert_ne!(returned, rat);
    s.cast("Test Frost Cut")
        .target_object(returned)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}

#[test]
fn losing_the_only_target_skips_the_draw_even_with_another_death() {
    let mut sc = scene();
    let first = sc.card(A, Battlefield, "Test Frost Rat");
    let victim = sc.card(B, Battlefield, "Test Frost Rat");
    sc.card(A, Hand, "Test Frost Bite");
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Bite")
        .target_object(first)
        .pass_all()
        .cast("Test Frost Cut")
        .target_object(victim)
        .pay()
        .cast("Test Frost Bite")
        .target_object(victim)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
}

#[test]
fn other_histories_and_target_groups_are_not_assumed() {
    for bad in [
        CUT.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        CUT.replace("ValidTgts$ Creature", "ValidTgts$ Artifact"),
        CUT.replace("Graveyard_from_Battlefield", "Exile_from_Battlefield"),
        CUT.replace("!IsRemembered", "IsRemembered"),
        CUT.replace("DB$ Draw", "DB$ Draw | NumCards$ 3"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
