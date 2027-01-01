//! D-1099. Use the announced X for each legal target in one copy instruction.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Prism Storm";
const SPELL: &str = "Name:Test Prism Storm\nManaCost:X X X U\nTypes:Instant\n\
A:SP$ CopyPermanent | ValidTgts$ Permanent | TargetMin$ X | TargetMax$ X | NumCopies$ X | SpellDescription$ Text.\n\
SVar:X:Count$xPaid\nOracle:Text.";
const FOX: &str = "Name:Test Bright Fox\nManaCost:3\nTypes:Creature Fox\nPT:3/2\nOracle:";
const WATCH: &str = "Name:Test Prism Watch\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ ChangesZoneAll | ValidCards$ Permanent | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 5\nOracle:Whenever one or more permanents enter, gain 5 life.";
const RECALL: &str = "Name:Test Hasty Dash\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPELL, FOX, WATCH, RECALL], &[]),
        1099,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &["Island"; 7]);
    sc.card(A, Battlefield, "Test Prism Watch");
    sc.cards(A, Hand, &[NAME, "Test Hasty Dash"]);
    let fox = sc.card(B, Battlefield, "Test Bright Fox");
    let land = sc.card(B, Battlefield, "Mountain");
    (Script::new(sc.build()), fox, land)
}
fn copies(s: &Script, name: &str) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| {
            s.st.object(id).is_token && s.st.object(id).owner == A && chars(&s.st, id).name == name
        })
        .count()
}
#[test]
fn one_batch_copies_both_models_twice_at_x_two_even_if_one_target_is_later_lost() {
    for lose in [false, true] {
        let (mut s, fox, land) = scene();
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("For each of X target permanents, create X tokens"),
            "{text}"
        );
        s.cast(NAME).x(2);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
        for bad in [vec![1], vec![0, 0], vec![0, 1, 2]] {
            assert!(s.decision().validate(&Response::Pick(bad)).is_err());
        }
        let choices = [fox, land]
            .into_iter()
            .map(|id| {
                s.options()
                    .iter()
                    .position(
                        |o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id),
                    )
                    .unwrap()
            })
            .collect();
        s.respond(Response::Pick(choices)).pay();
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::ManaPaid {
                    player: A,
                    amount: 7,
                    ..
                }
            )),
            1
        );
        if lose {
            s.cast("Test Hasty Dash").target_object(fox).pass_all();
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut replay] {
            game.pass_all();
            assert_eq!(copies(game, "Test Bright Fox"), if lose { 0 } else { 2 });
            assert_eq!(copies(game, "Mountain"), 2);
            assert_eq!(game.st.stack.len(), 1);
            game.pass_all();
            assert_eq!(game.st.player(A).life, 25);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn zero_copies_resolves_but_losing_all_targets_fizzles() {
    for x in [0, 1] {
        let (mut s, fox, _) = scene();
        s.cast(NAME).x(x);
        if x == 1 {
            s.target_object(fox);
        }
        s.pay();
        if x == 1 {
            s.cast("Test Hasty Dash").target_object(fox).pass_all();
        }
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), x as usize);
        assert!(s.st.stack.is_empty());
        assert_eq!(copies(&s, "Test Bright Fox"), 0);
    }
}
#[test]
fn unsupported_group_copy_shapes_stay_blocked() {
    for bad in [
        SPELL.replace("TargetMin$ X", "TargetMin$ 0"),
        SPELL.replace("ValidTgts$ Permanent", "ValidTgts$ Player"),
        SPELL.replace("Count$xPaid", "Count$CardsInHand"),
        SPELL.replace("NumCopies$ X", "NumCopies$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
