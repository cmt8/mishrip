//! D-581. See docs/rules-notes/d581-mana-producing-objects.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId,
    mana::ManaType::{Green, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MARK: &str = "Name:Test Red Bark\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ TapsForMana | ValidCard$ Land | TriggerZones$ Battlefield | Execute$ Hit | TriggerDescription$ Text.\n\
 SVar:Hit:DB$ DealDamage | Defined$ TriggeredActivator | NumDmg$ 2\n\
 Oracle:Whenever a player taps a land for mana, this enchantment deals 2 damage to that player.";
const BOUNCE: &str = "Name:Test Red Gust\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ TapsForMana | ValidCard$ Land | TriggerZones$ Battlefield | Execute$ Return | TriggerDescription$ Text.\n\
 SVar:Return:DB$ ChangeZone | Origin$ Battlefield | Destination$ Hand | Defined$ TriggeredCardLKICopy\n\
 Oracle:Whenever a land is tapped for mana, return it to its owner's hand.";
const OFF: &str = "Name:Test Silent Ember\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ TapsForMana | ValidCard$ Land | TriggerZones$ Battlefield | Activator$ Player.!Active | Execute$ Break | TriggerDescription$ Text.\n\
 SVar:Break:DB$ Destroy | Defined$ TriggeredCardLKICopy\n\
 Oracle:Whenever a player taps a land for mana outside their turn, destroy that land.";
const LAND: &str = "Name:Test Red Shoal\nManaCost:no cost\nTypes:Land Mountain\nOracle:";
const EXPEND: &str = "Name:Test Red Ash\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Red Rock\nManaCost:2\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
fn setup(mark: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[mark, LAND, EXPEND, ROCK], &[]),
        581,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(C, Battlefield, "Test Red Bark");
    sc.cards(
        A,
        Battlefield,
        &[
            "Test Red Shoal",
            "Test Red Ash",
            "Test Red Rock",
            "Mountain",
            "Forest",
        ],
    );
    sc
}

#[test]
fn use_actual_types_and_the_player_who_made_the_mana() {
    for (what, source, mana, yes) in [
        ("Land", "Test Red Rock", Red, false),
        ("Land", "Mountain", Red, true),
        ("Land.nonBasic", "Mountain", Red, false),
        ("Land.nonBasic", "Test Red Shoal", Red, true),
        ("Mountain", "Forest", Green, false),
        ("Mountain", "Test Red Shoal", Red, true),
        ("Artifact", "Test Red Rock", Red, true),
    ] {
        let mark = MARK.replace("ValidCard$ Land", &format!("ValidCard$ {what}"));
        let mut s = Script::new(setup(&mark).build());
        s.tap(source, mana);
        assert_eq!(s.st.stack.len(), usize::from(yes), "{what} {source}");
        if yes {
            assert_eq!(s.st.stack[0].facts.player, Some(A));
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, if yes { 38 } else { 40 });
        assert_eq!(s.st.player(C).life, 40);
    }
}

#[test]
fn a_sacrificed_land_still_produces_and_triggers_once_with_last_known_types() {
    let mut s = Script::new(setup(MARK).build());
    s.tap("Test Red Ash", Green);
    assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 2);
    assert!(s.find(A, Graveyard, "Test Red Ash").is_some());
    assert_eq!(s.st.stack.len(), 1);
    let src = s.find(C, Battlefield, "Test Red Bark").unwrap();
    let words = rules_text(s.st.card_def(src)).join(" ");
    assert!(words.contains("a player taps a land for mana"), "{words}");
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.player(A).life, 38);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

fn other(watch: &str, name: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, EXPEND], &[]),
        581,
    );
    sc.card(C, Battlefield, name);
    sc.cards(A, Battlefield, &["Test Red Ash", "Forest"]);
    sc.card(B, Battlefield, "Mountain");
    Script::new(sc.build())
}
#[test]
fn follow_the_mana_source_only_while_it_is_the_same_object() {
    let mut s = other(BOUNCE, "Test Red Gust");
    s.tap("Test Red Ash", Green);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Red Ash").is_some());
    s.tap("Forest", Green).pass_all();
    assert!(s.find(A, Hand, "Forest").is_some());
}
#[test]
fn compare_the_activator_to_the_active_player_not_to_the_source_controller() {
    let mut s = other(OFF, "Test Silent Ember");
    s.tap("Forest", Green);
    assert!(s.st.stack.is_empty());
    s.pass().tap("Mountain", Red);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Graveyard, "Mountain").is_some());
}

#[test]
fn no_unbound_activators_or_unchecked_conditions() {
    for bad in [
        MARK.replace("ValidCard$ Land", "ValidCard$ Land.YouCtrl"),
        MARK.replace("ValidCard$ Land", "ValidCard$ Land | Produced$ G"),
        MARK.replace(
            "ValidCard$ Land",
            "ValidCard$ Land | Activator$ Player.Active",
        ),
        MARK.replace("TriggeredActivator", "TriggeredOpponent"),
        OFF.replace("TriggeredCardLKICopy", "TriggeredAttacker"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_mana_trigger_and_a_normal_trigger_on_different_players_taps() {
    let watch = "Name:Test Red Snow\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ TapsForMana | ValidCard$ Land | Activator$ You | Execute$ Mana | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
 SVar:Mana:DB$ ManaReflected | ColorOrType$ Type | ReflectProperty$ Produced | Defined$ You\n\
 T:Mode$ TapsForMana | ValidCard$ Land | Activator$ Opponent | Execute$ Stop | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Stop:DB$ Pump | Defined$ TriggeredCardLKICopy | Duration$ Permanent | KW$ HIDDEN This card doesn't untap during your next untap step.\n\
 Oracle:Whenever an opponent taps a land for mana, that land doesn't untap during its controller's next untap step.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch], &[]),
        581,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::End);
    sc.cards(A, Battlefield, &["Test Red Snow", "Forest"]);
    let land = sc.card(B, Battlefield, "Mountain");
    let mut s = Script::new(sc.build());
    s.tap("Forest", Green);
    assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 2);
    assert!(s.st.stack.is_empty());
    s.pass().tap("Mountain", Red);
    assert_eq!(s.st.player(B).mana_pool.amounts[Red.index()], 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.object(land).tapped);
    let n = s.st.turn.turn_number;
    for _ in 0..150 {
        if s.st.turn.turn_number > n && s.st.turn.active == B {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(!s.st.object(land).tapped);
}
