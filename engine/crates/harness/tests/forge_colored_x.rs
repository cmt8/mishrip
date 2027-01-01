//! D-2118. See docs/rules-notes/d2118-colored-x.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, Primitive, Response,
    mana::ManaType::{Black, Green},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Spiteful Cloud";
const CLOUD:&str="Name:Test Spiteful Cloud
ManaCost:1 B
Types:Creature Elemental
PT:1/2
A:AB$ DamageAll | Cost$ X | XColor$ Black | NumDmg$ X | ValidCards$ Creature | ValidPlayers$ Player | ValidDescription$ each creature and each player. | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
const BOW:&str="Name:Test Iron Bow
ManaCost:2
Types:Artifact
A:AB$ DealDamage | Cost$ T X | XColor$ Red | ValidTgts$ Creature | NumDmg$ X | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
const GUIDE: &str = "Name:Test Golden Guide
ManaCost:1 W
Types:Creature Bird
PT:2/4
A:AB$ Charm | Cost$ X T | XColor$ White | Choices$ Guard,Mend
SVar:Guard:DB$ PreventDamage | ValidTgts$ Creature | Amount$ X | SpellDescription$ Text.
SVar:Mend:DB$ GainLife | Defined$ You | LifeAmount$ X | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
const SHIELD: &str = "Name:Test Shield Fox\nManaCost:U\nTypes:Creature Fox\nPT:1/6\n\
S:Mode$ RaiseCost | ValidTarget$ Fox.YouCtrl+inZoneBattlefield | Activator$ Player.Opponent | Type$ Ability | Amount$ 2 | Description$ Text.\nOracle:Protect a target you control.";
const CUT: &str = "Name:Test Pulley\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Ability | ValidCard$ Artifact.YouCtrl | AffectedZone$ Battlefield | Amount$ 2 | Description$ Text.\nOracle:Text.";
const FLOOR: &str = "Name:Test Lever\nManaCost:2\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Ability | ValidCard$ Artifact.YouCtrl | AffectedZone$ Battlefield | Amount$ 2 | MinMana$ 1 | Description$ Text.\nOracle:Text.";
const HAG: &str = "Name:Test Red Hag\nManaCost:B\nTypes:Creature Wizard\nPT:1/2\nS:Mode$ Continuous | Affected$ You | AddKeyword$ PayLifeInsteadOf:B | Description$ Text.\nOracle:Text.";
const GLASS: &str = "Name:Test Rose Glass\nManaCost:3\nTypes:Artifact\nS:Mode$ ManaConvert | ValidPlayer$ You | ManaConversion$ AnyType->AnyColor | Description$ Text.\nOracle:You may spend mana as though it were mana of any color.";
const INK: &str = "Name:Test Black Ink\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ B | Amount$ 2 | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[CLOUD, BOW, GUIDE, SHIELD, CUT, FLOOR, HAG, GLASS, INK],
            &[],
        ),
        2118,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, cards);
    sc
}
fn maximum(s: &Script, max: u32) {
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
}
#[test]
fn only_usable_mana_of_the_required_color_pays_for_damage() {
    let mut sc = scene(&["Swamp", "Swamp", "Forest", "Test Black Ink", "Test Red Hag"]);
    let id = sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(id))
            .join(" ")
            .contains("Spend only black mana on X.")
    );
    s.activate(NAME);
    maximum(&s, 2);
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(3)).is_err());
    assert_eq!(s.st.state_hash(), before);
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resumed] {
        g.x(2).pay().pass_all();
        assert_eq!(
            g.count(|e| matches!(e,Event::ManaPaid{player:A,mana,..} if mana==&[Black,Black])),
            1
        );
        for who in [A, B] {
            assert_eq!(g.st.player(who).life, 38);
        }
        assert!(g.find(A, Graveyard, NAME).is_some());
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}
#[test]
fn as_though_changes_spending_but_keeps_actual_color_and_producer_restrictions() {
    for allowed in [false, true] {
        let mut sc = scene(&[NAME, "Test Black Ink", "Forest"]);
        if allowed {
            sc.card(A, Battlefield, "Test Rose Glass");
        }
        let mut s = Script::new(sc.build());
        s.activate(NAME);
        maximum(&s, u32::from(allowed));
        s.x(u32::from(allowed)).pay().pass_all();
        assert_eq!(s.st.player(B).life, 40 - i32::from(allowed));
        assert_eq!(
            s.count(|e| matches!(e,Event::ManaPaid{player:A,mana,..}if mana==&[Green])),
            usize::from(allowed)
        );
    }
}
#[test]
fn generic_reductions_and_their_floor_precede_the_color_rule() {
    for (cut, red, max) in [
        ("Test Pulley", false, 2),
        ("Test Lever", false, 0),
        ("Test Lever", true, 3),
    ] {
        let mut sc = scene(&[cut, "Forest"]);
        if red {
            sc.card(A, Battlefield, "Mountain");
        }
        let bow = sc.card(A, Battlefield, "Test Iron Bow");
        let target = sc.card(B, Battlefield, "Test Golden Guide");
        let mut s = Script::new(sc.build());
        s.activate("Test Iron Bow");
        maximum(&s, max);
        s.x(max).target_object(target).pay().pass_all();
        assert_eq!(s.st.object(target).damage_marked, max);
        assert!(s.st.object(bow).tapped);
    }
}
#[test]
fn target_taxes_do_not_need_red_mana() {
    for (red, cut, max) in [
        (false, false, 0),
        (true, false, 1),
        (false, true, 2),
        (true, true, 3),
    ] {
        let mut sc = scene(&["Test Iron Bow", "Forest", "Forest", "Forest"]);
        if red {
            sc.card(A, Battlefield, "Mountain");
        }
        if cut {
            sc.card(A, Battlefield, "Test Pulley");
        }
        let target = sc.card(B, Battlefield, "Test Shield Fox");
        let mut s = Script::new(sc.build());
        s.activate("Test Iron Bow");
        maximum(&s, max);
        s.x(max).target_object(target).pay().pass_all();
        assert_eq!(s.st.object(target).damage_marked, max);
    }
}
#[test]
fn both_modes_restrict_the_same_x() {
    for mode in [0, 1] {
        let mut sc = scene(&["Forest", "Plains", "Test Iron Bow", "Mountain"]);
        let guide = sc.card(A, Battlefield, "Test Golden Guide");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(guide)).join(" ");
        assert!(
            text.contains("Spend only white mana on X. Choose one"),
            "{text}"
        );
        s.activate("Test Golden Guide").mode(mode);
        maximum(&s, 1);
        s.x(1);
        if mode == 0 {
            s.target_object(guide);
        }
        s.pay().pass_all();
        assert!(s.st.object(guide).tapped);
        assert_eq!(s.st.player(A).life, 40 + i32::from(mode));
        s.activate("Test Iron Bow")
            .x(1)
            .target_object(guide)
            .pay()
            .pass_all();
        assert_eq!(s.st.object(guide).damage_marked, u32::from(mode));
    }
}
#[test]
fn unknown_colors_mixed_prices_and_nonactivation_x_are_blocked() {
    for bad in [
        CLOUD.replace("Black", "Black,Red"),
        CLOUD.replace("Black", "ChosenColor"),
        CLOUD.replace("Cost$ X", "Cost$ 1 X"),
        BOW.replace("T X", "T X X"),
        GUIDE.replace("X T", "X T Sac<1/CARDNAME>"),
        GUIDE.replace("White", "Yellow"),
        CLOUD
            .replace("AB$ DamageAll | Cost$ X", "SP$ DamageAll")
            .replace("Creature Elemental\nPT:1/2", "Sorcery")
            .replace("1 B", "X B"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
