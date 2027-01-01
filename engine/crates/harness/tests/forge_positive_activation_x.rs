//! D-1012. A positive lower bound belongs to the activation's X.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND:&str="Name:Test Sand Gate
ManaCost:no cost
Types:Land
A:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.
A:AB$ Animate | Cost$ X R XMin1 | Defined$ Self | Power$ X | Toughness$ X | Types$ Creature,Rat | Colors$ Red | OverwriteColors$ True | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
const ROD: &str = "Name:Test Ember Rod
ManaCost:2
Types:Artifact
A:AB$ DealDamage | Cost$ XMin1 X X T | ValidTgts$ Player | NumDmg$ X | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
const BAT:&str="Name:Test Cloud Bat
ManaCost:1 U
Types:Creature Bat
PT:1/2
A:AB$ Charm | Cost$ XMin1 X SubCounter<X/P1P1/NICKNAME> | Choices$ Hit,Heal | AdditionalDescription$ Text.
SVar:Hit:DB$ DealDamage | ValidTgts$ Player | NumDmg$ X
SVar:Heal:DB$ GainLife | LifeAmount$ X | Defined$ You
SVar:X:Count$xPaid
Oracle:Text.";
const BOOK: &str = "Name:Test Old Book
ManaCost:3
Types:Artifact
A:AB$ Draw | Cost$ XMin1 1 Sac<X/Creature> | NumCards$ X | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
fn scene(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LAND, ROD, BAT, BOOK], &[]),
        1012,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &vec!["Mountain"; n]);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn can(s: &Script, name: &str) -> bool {
    s.has(|game, o| matches!(o,OptionDesc::ActivateAbility{source,..}if game.name(*source)==name))
}
#[test]
fn animation_can_use_its_own_mana_but_still_needs_another_source() {
    for n in 0..=3 {
        let mut sc = scene(n);
        let land = sc.card(A, Battlefield, "Test Sand Gate");
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s, "Test Sand Gate"), n > 0);
        if n == 0 {
            continue;
        }
        let text = rules_text(s.st.card_def(land)).join(" ");
        assert!(text.contains("X can't be 0"), "{text}");
        s.activate("Test Sand Gate");
        assert_eq!(
            s.decision().prim,
            Primitive::PickNumber {
                min: 1,
                max: n as u32
            }
        );
        let before = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Number(0)).is_err());
        assert_eq!(before, s.st.state_hash());
        s.x(n as u32).pay().pass_all();
        assert_eq!(chars(&s.st, land).power, Some(n as i32));
        assert!(s.st.object(land).tapped);
    }
}
#[test]
fn two_mana_symbols_share_one_positive_value() {
    for n in 1..=4 {
        let mut sc = scene(n);
        sc.card(A, Battlefield, "Test Ember Rod");
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s, "Test Ember Rod"), n >= 2);
        if n < 2 {
            continue;
        }
        s.activate("Test Ember Rod");
        let x = n as u32 / 2;
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 1, max: x });
        s.x(x).target_player(B).pay().pass_all();
        assert_eq!(s.st.player(B).life, 40 - x as i32);
    }
}
#[test]
fn counters_and_mana_must_both_cover_the_value_in_every_mode() {
    for (lands, counters) in [(0, 1), (2, 0), (1, 3), (4, 2)] {
        let mut sc = scene(lands);
        let bat = sc.card(A, Battlefield, "Test Cloud Bat");
        sc.counters(bat, CounterKind::PlusOne, counters);
        let mut s = Script::new(sc.build());
        let n = counters.min(lands as u32);
        assert_eq!(can(&s, "Test Cloud Bat"), n > 0);
        if n == 0 {
            continue;
        }
        s.activate("Test Cloud Bat").mode(0);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 1, max: n });
        s.x(n);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.target_player(B).pay();
            assert_eq!(
                g.st.object(bat).counters_of(CounterKind::PlusOne),
                counters - n
            );
            g.pass_all();
            assert_eq!(g.st.player(B).life, 40 - n as i32);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn one_or_more_sacrifices_are_still_chosen_on_payment() {
    for count in 0..=2 {
        let mut sc = scene(1);
        sc.card(A, Battlefield, "Test Old Book");
        sc.cards(A, Battlefield, &vec!["Test Cloud Bat"; count]);
        sc.card(B, Battlefield, "Test Cloud Bat");
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s, "Test Old Book"), count > 0);
        if count == 0 {
            continue;
        }
        s.activate("Test Old Book");
        assert_eq!(
            s.decision().prim,
            Primitive::PickNumber {
                min: 1,
                max: count as u32
            }
        );
        s.x(1).pay();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        assert_eq!(s.options().len(), count);
        s.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    }
}
#[test]
fn the_lower_bound_requires_an_independently_bound_x() {
    for bad in [
        ROD.replace("XMin1 X X T", "XMin1 T"),
        ROD.replace("XMin1", "XMin2"),
        ROD.replace("XMin1", "XMin1 XMin1"),
        ROD.replace("Count$xPaid", "Count$CardPower"),
        BAT.replace("NICKNAME", "Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
