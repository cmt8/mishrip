//! D-1114. An entering creature and the recipient of damage can differ.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE:&str="Name:Test Bramble Spinner
ManaCost:1 G
Types:Creature Spider
PT:1/4
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Hit | TriggerDescription$ Text.
SVar:Hit:DB$ DealDamage | Defined$ TriggeredCardLKICopy | NumDmg$ 3 | RememberDamaged$ True | SubAbility$ Boost
SVar:Boost:DB$ Pump | Defined$ Self | NumAtt$ +4 | ConditionDefined$ Remembered | ConditionPresent$ Creature.Bird | ConditionCompare$ EQ1 | ConditionDescription$ Text. | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Whenever a companion enters, sting it. If a Bird is dealt damage this way, grow.";
const SPARROW: &str = "Name:Test Bramble Sparrow\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Flash\nK:Shroud\nOracle:Text.";
const OWL: &str =
    "Name:Test Bramble Owl\nManaCost:0\nTypes:Creature Bird\nPT:2/4\nK:Flash\nOracle:Text.";
const TOAD: &str =
    "Name:Test Bramble Toad\nManaCost:0\nTypes:Creature Frog\nPT:1/4\nK:Flash\nOracle:Text.";
const GUARD: &str = "Name:Test Bramble Guard\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Bramble Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test Bramble Shell\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Types$ Enchantment | RemoveCardTypes$ True | RemoveCreatureTypes$ True | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const LINK: &str = "Name:Test Bramble Link\nManaCost:0\nTypes:Enchantment Aura\nK:Flash\nK:Enchant:Creature\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.EnchantedBy | DamageTarget$ ReplacedTargetController | ReplaceWith$ Link | Description$ Text.\n\
SVar:Link:DB$ ReplaceEffect | VarName$ Affected | VarType$ Player | VarValue$ ReplacedTargetController\nOracle:Text.";
const WATCH: &str = "Name:Test Bramble Watcher\nManaCost:0\nTypes:Creature Bird\nPT:1/5\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | DamageTarget$ Self | ReplaceWith$ Take | Description$ Text.\n\
SVar:Take:DB$ ReplaceEffect | VarName$ Affected | VarType$ Card | VarValue$ Self\nOracle:Text.";
fn scene(shield: u32) -> Scenario {
    let guard = GUARD.replace("Amount$ 3", &format!("Amount$ {shield}"));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SOURCE, SPARROW, OWL, TOAD, &guard, KILL, STONE, LINK, WATCH],
            &[],
        ),
        1114,
    );
    sc.turn(A, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Bramble Sparrow",
            "Test Bramble Owl",
            "Test Bramble Toad",
            "Test Bramble Guard",
            "Test Bramble Crack",
            "Test Bramble Shell",
            "Test Bramble Link",
        ],
    );
    sc.card(A, Battlefield, "Test Bramble Spinner");
    sc
}
fn power(s: &Script) -> i32 {
    chars(
        &s.st,
        s.find(A, Battlefield, "Test Bramble Spinner").unwrap(),
    )
    .power
    .unwrap()
}
#[test]
fn an_untargeted_lethal_hit_counts_once_and_a_different_type_only_takes_damage() {
    let mut s = Script::new(scene(3).build());
    let source = s.find(A, Battlefield, "Test Bramble Spinner").unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("If a Bird is dealt damage this way") && text.contains("+4/+0"),
        "{text}"
    );
    s.cast("Test Bramble Sparrow").pass_all().pass_all();
    assert!(s.find(A, Graveyard, "Test Bramble Sparrow").is_some());
    assert_eq!(power(&s), 5);
    s.cast("Test Bramble Toad").pass_all().pass_all();
    let toad = s.find(A, Battlefield, "Test Bramble Toad").unwrap();
    assert_eq!(s.st.object(toad).damage_marked, 3);
    assert_eq!(power(&s), 5);
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    assert_eq!(power(&s), 1);
}
#[test]
fn only_damage_remaining_after_prevention_grants_the_bonus() {
    for n in [2, 3] {
        let mut s = Script::new(scene(n).build());
        s.cast("Test Bramble Owl").pass_all();
        let owl = s.find(A, Battlefield, "Test Bramble Owl").unwrap();
        s.cast("Test Bramble Guard").target_object(owl).pass_all();
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut copy] {
            game.pass_all();
            assert_eq!(game.st.object(owl).damage_marked, 3 - n);
            assert_eq!(power(game), if n == 3 { 1 } else { 5 });
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn redirection_to_a_player_or_a_different_permanent_changes_the_answer() {
    for watcher in [false, true] {
        let mut sc = scene(3);
        if watcher {
            sc.card(A, Battlefield, "Test Bramble Watcher");
        }
        let mut s = Script::new(sc.build());
        let name = if watcher {
            "Test Bramble Toad"
        } else {
            "Test Bramble Owl"
        };
        s.cast(name).pass_all();
        let entrant = s.find(A, Battlefield, name).unwrap();
        s.cast("Test Bramble Link")
            .target_object(entrant)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.object(entrant).damage_marked, 0);
        assert_eq!(power(&s), if watcher { 5 } else { 1 });
        assert_eq!(s.st.player(A).life, if watcher { 40 } else { 37 });
    }
}
#[test]
fn the_source_may_leave_but_the_recipient_still_has_to_be_damageable() {
    for (name, source_leaves) in [
        ("Test Bramble Crack", true),
        ("Test Bramble Crack", false),
        ("Test Bramble Shell", false),
    ] {
        let mut s = Script::new(scene(3).build());
        s.cast("Test Bramble Owl").pass_all();
        let source = s.find(A, Battlefield, "Test Bramble Spinner").unwrap();
        let entrant = s.find(A, Battlefield, "Test Bramble Owl").unwrap();
        s.cast(name)
            .target_object(if source_leaves { source } else { entrant })
            .pass_all()
            .pass_all();
        assert_eq!(
            s.events.iter().any(
                |event| matches!(event,Event::DamageDealt{source:id,amount:3,..} if *id==source)
            ),
            source_leaves
        );
        if !source_leaves {
            assert_eq!(power(&s), 1);
        }
    }
}
#[test]
fn changed_conditions_or_memory_do_not_compile() {
    for (old, new) in [
        ("EQ1", "EQ2"),
        ("RememberDamaged$ True", "RememberDamaged$ False"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("NumAtt$ +4", "NumAtt$ +4 | Duration$ Permanent"),
        ("a Bird is", "a Wolf is"),
        ("Creature.Bird", "Creature.Bird+YouCtrl"),
    ] {
        assert!(
            !forge_test_blockers(&SOURCE.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
