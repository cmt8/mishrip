//! D-2806. CR 105.2, 120.2b, 120.8, 120.9, 603.2c and 608.2h.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Test Pine Fox";
const RAIN: &str = "Test Pine Rain";
const EGG: &str = "Test Pine Egg";
const SHIELD: &str = "Test Pine Veil";
const CROW: &str = "Test Pine Crow";
const WATCH: &str = "Name:Test Pine Fox\nManaCost:1 R\nTypes:Creature Fox\nPT:2/4\n\
T:Mode$ DamageDealtOnce | TriggerZones$ Battlefield | ValidSource$ Card.RedSource+YouCtrl | ValidTarget$ Player,Permanent | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const FLOOD: &str = "Name:Test Pine Rain\nManaCost:R U\nTypes:Instant\nA:SP$ DamageAll | ValidCards$ Creature | ValidPlayers$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Pine Crow\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nOracle:";
const FUSE: &str = "Name:Test Pine Egg\nManaCost:R\nTypes:Artifact Creature Egg\nPT:1/3\nA:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const VEIL: &str = "Name:Test Pine Veil\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[watch, FLOOD, FUSE, BIRD, VEIL], &[]),
        2806,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
        sc.cards(p, Battlefield, &["Mountain", "Island"]);
    }
    let id = sc.card(A, Battlefield, FOX);
    (sc, id)
}
#[test]
fn one_multicolored_spell_counts_once_across_all_recipients() {
    for (color, player, hit) in [
        ("Red", A, true),
        ("Blue", A, true),
        ("Green", A, false),
        ("Red", B, false),
    ] {
        let (mut sc, id) = scene(&WATCH.replace("RedSource", &format!("{color}Source")));
        sc.card(player, Hand, RAIN);
        sc.card(C, Battlefield, EGG);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains(&format!("{} source you control", color.to_lowercase())),
            "{text}"
        );
        if player == B {
            s.pass();
        }
        s.cast(RAIN).pay().pass_all();
        for seat in [A, B, C] {
            assert_eq!(s.st.player(seat).life, 19);
        }
        assert_eq!(s.st.stack.len(), usize::from(hit));
        if hit {
            s.pass_all();
        }
        assert_eq!(s.st.object(id).counters_of(K::PlusOne), u32::from(hit));
    }
}
#[test]
fn a_sacrificed_source_keeps_its_color_but_prevented_damage_does_not_count() {
    for prevent in [false, true] {
        let (mut sc, id) = scene(WATCH);
        sc.card(A, Battlefield, EGG);
        sc.card(A, Hand, SHIELD);
        let mut s = Script::new(sc.build());
        if prevent {
            s.cast(SHIELD).target_player(B).pass_all();
        }
        s.activate(EGG).target_player(B);
        assert!(s.find(A, Graveyard, EGG).is_some());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.stack.len(), usize::from(!prevent));
            assert_eq!(g.st.player(B).life, if prevent { 20 } else { 19 });
            if !prevent {
                g.pass_all();
            }
            assert_eq!(g.st.object(id).counters_of(K::PlusOne), u32::from(!prevent));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn simultaneous_damage_by_two_red_creatures_including_the_observer() {
    let (mut sc, id) = scene(WATCH);
    sc.turn(A, Step::BeginningOfCombat);
    let egg = sc.card(A, Battlefield, EGG);
    let other = sc.card(A, Battlefield, CROW);
    let mut s = Script::new(sc.build());
    for _ in 0..30 {
        match s.kind() {
            ChoiceKind::Priority if !s.st.stack.is_empty() => break,
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers => {
                let picks = [id, egg, other]
                    .into_iter()
                    .filter_map(|attacker| {
                        s.options().iter().position(|o| {
                            *o == OptionDesc::Attack {
                                attacker,
                                defender: B,
                            }
                        })
                    })
                    .collect();
                s.respond(Response::Pick(picks))
            }
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(s.st.player(B).life, 16);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.object(id).counters_of(K::PlusOne), 2);
}
#[test]
fn unknown_source_colors_recipients_and_qualifiers_stay_blocked() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in [
        WATCH.replace("RedSource", "GoldSource"),
        WATCH.replace("RedSource+YouCtrl", "RedSource+Other+YouCtrl"),
        WATCH.replace("Player,Permanent", "Player"),
        WATCH.replace("DamageDealtOnce", "DamageDoneOnce"),
        WATCH.replace("Defined$ Self", "Defined$ TriggeredCard"),
        WATCH.replace("Execute$ Grow", "CombatDamage$ True | Execute$ Grow"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
