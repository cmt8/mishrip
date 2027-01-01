//! D-2567. Test both the mixed target and the later return independently.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const PAY:&str="Name:Test Furnace Tool
ManaCost:2
Types:Creature Elf
PT:2/2
A:AB$ DealDamage | Cost$ T Sac<1/Creature.Other;Artifact.Other/another creature or artifact> | ValidTgts$ Opponent,Battle | SubAbility$ Gain | NumDmg$ X | SpellDescription$ Text.
SVar:Gain:DB$ GainLife | LifeAmount$ X
SVar:X:Sacrificed$CardManaCost
Oracle:Text.";
const RISE:&str="Name:Test Furnace Call
ManaCost:2
Types:Creature Elf
PT:2/2
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Return | TriggerDescription$ Text.
SVar:Return:DB$ ChangeZone | ValidTgts$ Artifact.YouOwn,Creature.YouOwn | TargetMin$ 0 | TargetMax$ 1 | Origin$ Graveyard | Destination$ Battlefield | SubAbility$ Speed
SVar:Speed:DB$ Animate | Keywords$ Haste | Defined$ Targeted | Duration$ Permanent | AtEOT$ Exile
Oracle:Text.";
const SIEGE: &str = "Name:Test Furnace Siege\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Furnace Tower\nManaCost:no cost\nColors:red\nTypes:Creature Wall\nPT:0/4\nOracle:Text.";
const TOOL: &str = "Name:Test Bronze Tool\nManaCost:3\nTypes:Artifact\nOracle:Text.";
const COPY: &str = "Name:Test Bronze Mold\nManaCost:0\nTypes:Artifact\nK:ETBReplacement:Copy:Cast:Optional\nSVar:Cast:DB$ Clone | Choices$ Artifact.Other | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Bronze Wing\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:Text.";
const TAKE: &str = "Name:Test Take Wing\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BACK: &str = "Name:Test Return Wing\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Remove Stone\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Bronze Shield\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Clear Wing\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                PAY, RISE, SIEGE, TOOL, COPY, BIRD, TAKE, BACK, REMOVE, SHIELD, CLEAR,
            ],
            &[],
        ),
        2567,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn offering(g: &mut Script, id: ObjectId) {
    g.pick("sacrifice", |_, o| *o == OptionDesc::Card { card: id })
        .pay();
}
fn offered(g: &Script, t: Target) -> bool {
    g.has(|_, o| *o == OptionDesc::Target { target: t })
}
#[test]
fn the_controller_can_hit_their_own_battle_using_the_sacrificed_copys_value() {
    let mut sc = scene();
    let src = sc.card(A, Battlefield, "Test Furnace Tool");
    let tool = sc.card(A, Battlefield, "Test Bronze Tool");
    let siege = sc.card(A, Battlefield, "Test Furnace Siege");
    sc.counters(siege, CounterKind::DEFENSE, 5);
    sc.card(A, Hand, "Test Bronze Mold");
    let mut g = Script::new(sc.build());
    let text = rules_text(g.st.card_def(src)).join(" ");
    assert!(text.contains("opponent or battle"), "{text}");
    g.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    g.cast("Test Bronze Mold")
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Card { card: tool });
    let copy = g.find(A, Battlefield, "Test Bronze Mold").unwrap();
    g.activate("Test Furnace Tool");
    assert!(offered(&g, Target::Object(siege)));
    assert!(offered(&g, Target::Player(B)) && offered(&g, Target::Player(C)));
    assert!(!offered(&g, Target::Player(A)) && !offered(&g, Target::Object(src)));
    g.target_object(siege);
    assert!(!g.has(|_, o| *o == OptionDesc::Card { card: src }));
    offering(&mut g, copy);
    assert!(g.find(A, Graveyard, "Test Bronze Mold").is_some());
    g.st = load_json(&save_json(&g.st)).unwrap();
    g.pass_all();
    assert_eq!(g.st.player(A).life, 43);
    assert_eq!(g.st.object(siege).counters_of(CounterKind::DEFENSE), 2);
}

#[test]
fn prevention_does_not_change_the_life_gain_but_a_missing_target_stops_it() {
    for prevent in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Furnace Tool");
        let tool = sc.card(A, Battlefield, "Test Bronze Tool");
        let siege = sc.card(C, Battlefield, "Test Furnace Siege");
        sc.counters(siege, CounterKind::DEFENSE, 5);
        sc.card(
            A,
            Hand,
            if prevent {
                "Test Bronze Shield"
            } else {
                "Test Remove Stone"
            },
        );
        let mut g = Script::new(sc.build());
        g.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
        g.activate("Test Furnace Tool");
        if prevent {
            g.target_player(B);
        } else {
            g.target_object(siege);
        }
        offering(&mut g, tool);
        if prevent {
            g.cast("Test Bronze Shield").target_player(B);
        } else {
            g.cast("Test Remove Stone").target_object(siege);
        }
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, if prevent { 43 } else { 40 });
        assert_eq!(g.st.player(B).life, 40);
        assert!(g.find(A, Graveyard, "Test Bronze Tool").is_some());
    }
}

fn advance_to_end(g: &mut Script) {
    for _ in 0..40 {
        if g.st.turn.step == Step::End {
            return;
        }
        match g.kind() {
            ChoiceKind::Priority => g.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                g.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("did not reach the end step");
}

#[test]
fn optional_return_tracks_the_new_id_across_a_change_of_control() {
    for card in ["Test Bronze Tool", "Test Bronze Wing"] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Furnace Call");
        let old = sc.card(A, Graveyard, card);
        sc.card(B, Hand, "Test Take Wing");
        let other = sc.card(C, Graveyard, card);
        let mut g = Script::new(sc.build());
        g.pass_all();
        assert!(offered(&g, Target::Object(old)));
        assert!(!offered(&g, Target::Object(other)));
        g.target_object(old).pass_all();
        let now = g.find(A, Battlefield, card).unwrap();
        assert_ne!(old, now);
        assert!(chars(&g.st, now).has(Keyword::Haste));
        if card == "Test Bronze Wing" {
            g.pass()
                .cast("Test Take Wing")
                .target_object(now)
                .pass_all();
            assert_eq!(chars(&g.st, now).controller, B);
        }
        let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
        for s in [&mut g, &mut saved] {
            advance_to_end(s);
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert!(s.find(A, Exile, card).is_some());
        }
        assert_eq!(g.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn no_target_or_a_departed_target_cannot_affect_another_card() {
    for decline in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Furnace Call");
        let old = sc.card(A, Graveyard, "Test Bronze Wing");
        let keep = sc.card(A, Graveyard, "Test Bronze Wing");
        sc.card(A, Hand, "Test Clear Wing");
        let mut g = Script::new(sc.build());
        g.pass_all();
        if decline {
            g.respond(Response::Pick(vec![]));
        } else {
            g.target_object(old)
                .cast("Test Clear Wing")
                .target_object(old)
                .pass_all();
        }
        g.pass_all();
        assert!(g.find(A, Battlefield, "Test Bronze Wing").is_none());
        advance_to_end(&mut g);
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.object(keep).zone, Graveyard);
    }
}
#[test]
fn refuse_unbounded_or_unrelated_choices() {
    for bad in [
        RISE.replace("TargetMax$ 1", "TargetMax$ 2"),
        RISE.replace("Defined$ Targeted", "Defined$ Changed"),
        PAY.replace("Opponent,Battle", "Opponent,Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn the_same_card_recast_before_the_end_step_is_a_different_permanent() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Furnace Call");
    let bird = sc.card(A, Graveyard, "Test Bronze Wing");
    sc.card(A, Hand, "Test Return Wing");
    let mut g = Script::new(sc.build());
    g.pass_all().target_object(bird).pass_all();
    let first = g.find(A, Battlefield, "Test Bronze Wing").unwrap();
    g.cast("Test Return Wing").target_object(first).pass_all();
    for _ in 0..20 {
        if g.st.turn.step == Step::PostcombatMain {
            break;
        }
        match g.kind() {
            ChoiceKind::Priority => g.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                g.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    assert_eq!(g.st.turn.step, Step::PostcombatMain);
    g.cast("Test Bronze Wing").pass_all();
    let second = g.find(A, Battlefield, "Test Bronze Wing").unwrap();
    assert_ne!(first, second);
    assert!(!chars(&g.st, second).has(Keyword::Haste));
    advance_to_end(&mut g);
    if !g.st.stack.is_empty() {
        g.pass_all();
    }
    assert_eq!(g.find(A, Battlefield, "Test Bronze Wing"), Some(second));
}
