//! D-1817. A resolving choice, followed by independent redirection for this turn.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, events::DamageTarget,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const COVER:&str="Name:Test Take Cover
ManaCost:0
Types:Instant
A:SP$ ChooseCard | Choices$ Creature.YouCtrl,Planeswalker.YouCtrl | Mandatory$ True | SubAbility$ Guard | SpellDescription$ Text.
SVar:Guard:DB$ Effect | ReplacementEffects$ Shield | ExileOnMoved$ Battlefield | RememberObjects$ ChosenCard
SVar:Shield:Event$ DamageDone | ActiveZones$ Command | ValidTarget$ You,Permanent.YouCtrl | ReplaceWith$ Redirect | DamageTarget$ Remembered | Description$ Text.
SVar:Redirect:DB$ ReplaceEffect | VarName$ Affected | VarValue$ Remembered | VarType$ Card
Oracle:Text.";
const WALL: &str =
    "Name:Test Snow Wall\nManaCost:1\nTypes:Creature Wall\nPT:1/8\nK:Shroud\nOracle:Text.";
const BAT: &str = "Name:Test Hollow Bat\nManaCost:1\nTypes:Creature Bat\nPT:2/6\nOracle:Text.";
const WALKER: &str = "Name:Test Guide\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FLARE: &str = "Name:Test Polar Flare\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2\nOracle:Text.";
const REMOVE: &str = "Name:Test Vanish\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[COVER, WALL, BAT, WALKER, FLARE, REMOVE], &[]),
        1817,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Take Cover",
            "Test Polar Flare",
            "Test Polar Flare",
            "Test Polar Flare",
            "Test Vanish",
        ],
    );
    sc.card(B, Battlefield, "Test Hollow Bat");
    sc.card(A, Battlefield, "Forest");
    sc
}
fn point(s: &mut Script, id: ObjectId) {
    s.pick("choose recipient", |_, o| {
        *o == OptionDesc::Card { card: id }
    });
}

#[test]
fn cr_608_2d_choosing_a_shrouded_permanent_and_replacing_damage_to_either_kind_of_recipient() {
    let mut sc = setup();
    let wall = sc.card(A, Battlefield, "Test Snow Wall");
    let bat = sc.card(A, Battlefield, "Test Hollow Bat");
    let walker = sc.card(A, Battlefield, "Test Guide");
    sc.counters(walker, CounterKind::LOYALTY, 5);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Take Cover").unwrap())).join(" ");
    assert!(
        text.contains("creature or planeswalker you control")
            && text.contains("damage")
            && text.contains("instead"),
        "{text}"
    );
    s.cast("Test Take Cover");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 3);
    assert!(s.options().contains(&OptionDesc::Card { card: walker }));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        point(g, wall);
        g.cast("Test Polar Flare").target_player(A).pass_all();
        g.cast("Test Polar Flare").target_object(bat).pass_all();
        g.cast("Test Polar Flare").target_player(B).pass_all();
        assert_eq!(g.st.object(bat).damage_marked, 0);
        assert_eq!(g.st.object(wall).damage_marked, 4);
        assert_eq!(g.st.player(A).life, 20);
        assert_eq!(g.st.player(B).life, 18);
        assert_eq!(g.count(|e| matches!(e,Event::DamageDealt{target:DamageTarget::Object(id),amount:2,..} if *id==wall)),2);
        assert_eq!(g.count(|e| matches!(e, Event::DamagePrevented { .. })), 0);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_614_9_chosen_planeswalker_loses_loyalty_but_ceases_to_receive_after_departure() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, "Test Guide");
    sc.counters(id, CounterKind::LOYALTY, 5);
    let mut s = Script::new(sc.build());
    s.cast("Test Take Cover").pass_all();
    s.cast("Test Polar Flare").target_player(A).pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 3);
    s.cast("Test Vanish").target_object(id).pass_all();
    s.cast("Test Polar Flare").target_player(A).pass_all();
    assert_eq!(s.st.player(A).life, 18);
}

#[test]
fn cr_611_2a_no_eligible_permanent_or_later_turn_leaves_damage_unchanged() {
    for later in [false, true] {
        let mut sc = setup();
        if later {
            sc.card(A, Battlefield, "Test Snow Wall");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Take Cover").pass_all();
        if later {
            for _ in 0..5 {
                if s.st.turn.active == B {
                    break;
                }
                s.pass_all();
            }
            assert_eq!(s.st.turn.active, B);
            s.pass();
        }
        s.cast("Test Polar Flare").target_player(A).pass_all();
        assert_eq!(s.st.player(A).life, 18);
    }
}

#[test]
fn other_filters_recipients_and_unchecked_riders_are_blocked() {
    for (a, b) in [
        ("Mandatory$ True", "Mandatory$ False"),
        ("Creature.YouCtrl", "Creature.OppCtrl"),
        ("Battlefield", "Hand"),
        ("ChosenCard", "Self"),
        ("VarType$ Card", "VarType$ Player"),
        ("DamageTarget$ Remembered", "DamageTarget$ You"),
        ("You,Permanent.YouCtrl", "Opponent,Permanent.YouCtrl"),
        ("DB$ Effect", "DB$ Effect | Duration$ Permanent"),
    ] {
        assert!(
            !forge_test_blockers(&COVER.replace(a, b)).is_empty(),
            "{a}->{b}"
        );
    }
}
