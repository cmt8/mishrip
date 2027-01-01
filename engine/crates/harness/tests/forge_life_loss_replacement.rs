//! D-458. See docs/rules-notes/d458-life-loss-replacement.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response,
    events::DamageTarget,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Summer Sundial\nManaCost:2\nTypes:Artifact\n\
 R:Event$ LifeReduced | ValidPlayer$ Opponent | PlayerTurn$ True | ReplaceWith$ Double | ActiveZones$ Battlefield | Description$ Text.\n\
 SVar:Double:DB$ ReplaceEffect | VarName$ Amount | VarValue$ ReplaceCount$Amount/Twice\n\
 Oracle:If an opponent would lose life during your turn, they lose twice that much life instead.";
const LOSS: &str = "Name:Test Summer Loss\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Summer Shade\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PAID: &str = "Name:Test Summer Locket\nManaCost:0\nTypes:Artifact\nA:AB$ Draw | Cost$ PayLife<2> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LEECH: &str = "Name:Test Summer Leech\nManaCost:1\nTypes:Creature Leech\nPT:1/1\nK:Lifelink\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const INFECT: &str = "Name:Test Summer Venom\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nK:Infect\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BAN: &str = "Name:Test Summer Crown\nManaCost:1\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";

fn setup(count: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, LOSS, SHIELD, PAID, LEECH, INFECT, BAN], &[]),
        458,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 12);
    }
    for _ in 0..count {
        sc.card(A, Battlefield, "Test Summer Sundial");
    }
    sc.card(A, Battlefield, "Test Summer Leech");
    sc.card(A, Battlefield, "Test Summer Venom");
    sc.card(B, Battlefield, "Test Summer Locket");
    sc.cards(A, Hand, &["Test Summer Loss", "Test Summer Shade"]);
    sc
}

#[test]
fn only_opponents_on_the_sources_controllers_turn() {
    for (active, target, amount) in [(A, B, 6), (A, C, 6), (A, A, 3), (B, C, 3), (B, B, 3)] {
        let mut sc = setup(1);
        sc.turn(active, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        let src = s.find(A, Battlefield, "Test Summer Sundial").unwrap();
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(text.contains("an opponent would lose life during your turn, they lose twice that much life instead."),"{text}");
        if active == B {
            s.pass().pass();
        }
        s.cast("Test Summer Loss")
            .target_player(target)
            .pay()
            .pass_all();
        assert_eq!(s.st.player(target).life, 40 - amount);
        assert_eq!(s.st.player(target).life_lost_this_turn, amount as u32);
        assert_eq!(s.count(|e|matches!(e,Event::LifeChanged{player,delta,..} if *player==target && *delta == -amount)),1);
    }
}

#[test]
fn the_life_paid_is_modified_without_changing_the_cost() {
    let mut sc = setup(1);
    sc.life(B, 3);
    let mut s = Script::new(sc.build());
    s.pass().activate("Test Summer Locket").pay();
    assert_eq!(s.st.player(B).life, -1);
    assert_eq!(s.st.player(B).life_lost_this_turn, 4);
    assert!(!s.st.in_game(B));
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
}

#[test]
fn only_loss_after_prevention_changes_never_damage_or_lifelink() {
    let mut s = Script::new(setup(1).build());
    s.cast("Test Summer Shade")
        .target_player(B)
        .pay()
        .pass_all();
    s.activate("Test Summer Leech")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (42, 36));
    assert_eq!(s.st.player(B).damage_received_this_turn, 2);
    assert_eq!(s.st.player(B).life_lost_this_turn, 4);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::DamageDealt {
                amount: 2,
                target: DamageTarget::Player(B),
                ..
            }
        )),
        1
    );
    s.activate("Test Summer Venom")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(s.st.player(B).counters.get(&CounterKind::POISON), Some(&3));
}

#[test]
fn a_prohibited_loss_does_not_receive_a_replacement() {
    let mut sc = setup(2);
    sc.card(B, Battlefield, "Test Summer Crown");
    let mut s = Script::new(sc.build());
    s.cast("Test Summer Loss").target_player(B).pay().pass_all();
    s.activate("Test Summer Leech")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (43, 40));
    assert_eq!(s.st.player(B).damage_received_this_turn, 3);
    assert_eq!(s.count(|e| matches!(e, Event::Replaced { .. })), 0);
}

#[test]
fn order_competing_replacements_before_committing_damage_and_resume() {
    let mut s = Script::new(setup(2).build());
    s.activate("Test Summer Leech")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseReplacement));
    assert_eq!(s.options().len(), 2);
    assert!(player_view(&s.st, A).decision.is_none());
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let before = s.events.len();
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![1]));
        assert_eq!((g.st.player(A).life, g.st.player(B).life), (43, 28));
        assert_eq!(g.st.player(B).damage_received_this_turn, 3);
        assert_eq!(g.st.player(B).life_lost_this_turn, 12);
        assert_eq!(g.count(|e| matches!(e, Event::Replaced { .. })), 2);
    }
    assert_eq!(&s.events[before..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn preserve_life_floors_other_turns_and_amounts_as_blockers() {
    for bad in [
        WATCH.replace("ValidPlayer$ Opponent", "ValidPlayer$ You"),
        WATCH.replace("PlayerTurn$ True", "PlayerTurn$ False"),
        WATCH.replace("PlayerTurn$ True", "PlayerTurn$ True | IsDamage$ True"),
        WATCH.replace("ActiveZones$ Battlefield", "ActiveZones$ Command"),
        WATCH.replace("VarName$ Amount", "VarName$ Result"),
        WATCH.replace("/Twice", "/Plus.1"),
        WATCH.replace("$Amount/Twice", "$LifeGained/Twice"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
