//! D-1146. Replacements for losing unspent mana at step boundaries.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    layers::chars,
    mana::ManaType::{Blue, Colorless, Green, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STORE: &str = "Name:Test Glass Bank\nManaCost:3\nTypes:Artifact\n\
 R:Event$ LoseMana | ValidPlayer$ You | ActiveZones$ Battlefield | ReplacementResult$ Replaced | ReplaceWith$ Shift | Description$ Text.\n\
 SVar:Shift:DB$ ReplaceMana | ReplaceType$ C\nOracle:Text.";
const TANK: &str = "Name:Test Broad Jar\nManaCost:2\nTypes:Creature Spirit\nPT:1/1\n\
 S:Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Flying & Indestructible | CheckSVar$ Total | SVarCompare$ GE2 | Description$ Text.\n\
 SVar:Total:Count$ManaPool:All\nOracle:Text.";
const SEAL: &str = "Name:Test Leaf Seal\nManaCost:0\nTypes:Artifact\n\
 S:Mode$ UnspentMana | ValidPlayer$ You | ManaType$ Green | Description$ Text.\nOracle:Text.";
const FLAME: &str = "Name:Test Tiny Flame\nManaCost:2\nTypes:Creature Knight\nPT:1/2\nK:Firebending:2\nOracle:Firebending 2";
const SPECIAL: &str = "Name:Test Drop Lens\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T | Produced$ U | RestrictValid$ Spell.Creature | AddsNoCounter$ True | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Smash Bank\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const BODY: &str = "Name:Test Quarry Dove\nManaCost:C\nTypes:Creature Bird\nPT:1/1\nOracle:";
const HEAL: &str = "Name:Test Quarry Well\nManaCost:C\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let red = STORE
        .replace("Test Glass Bank", "Test Ember Bank")
        .replace("ReplaceType$ C", "ReplaceType$ Red");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[STORE, &red, TANK, SEAL, FLAME, SPECIAL, BREAK, BODY, HEAL],
            &[],
        ),
        1146,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Glass Bank");
    sc
}
fn to(s: &mut Script, step: Step) {
    for _ in 0..40 {
        if s.st.turn.active == A && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("missed {step:?}");
}
#[test]
fn convert_only_the_controller_pool_and_stop_at_the_next_boundary_after_removal() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest", "Island"]);
    sc.card(B, Battlefield, "Island");
    sc.card(A, Hand, "Test Smash Bank");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Glass Bank").unwrap();
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("If you would lose unspent mana, that mana becomes colorless instead"),
        "{words}"
    );
    s.tap("Forest", Green)
        .tap("Island", Blue)
        .pass()
        .tap("Island", Blue);
    to(&mut s, Step::PostcombatMain);
    assert_eq!(s.st.player(A).mana_pool.amounts[Colorless.index()], 2);
    assert_eq!(s.st.player(B).mana_pool.total(), 0);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ManaConverted {
                player: A,
                amount: 2,
                mana: Colorless
            }
        )),
        1
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::ManaAdded { player: A, .. })),
        2
    );
    s.cast("Test Smash Bank")
        .target("Test Glass Bank")
        .pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 2);
    s.pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
}
#[test]
fn keep_the_restriction_and_spending_rider_while_counting_each_unit_once() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Drop Lens", "Forest"]);
    let tank = sc.card(A, Battlefield, "Test Broad Jar");
    sc.cards(A, Hand, &["Test Quarry Dove", "Test Quarry Well"]);
    let mut s = Script::new(sc.build());
    s.tap("Test Drop Lens", Blue);
    assert!(!chars(&s.st, tank).has(Keyword::Flying));
    s.tap("Forest", Green);
    assert!(chars(&s.st, tank).has(Keyword::Flying));
    to(&mut s, Step::PostcombatMain);
    assert!(chars(&s.st, tank).has(Keyword::Indestructible));
    assert_eq!(s.st.player(A).restricted_mana[0].mana, Colorless);
    s.cast("Test Quarry Well").pay().pass_all();
    assert!(!chars(&s.st, tank).has(Keyword::Flying));
    s.cast("Test Quarry Dove").pay();
    assert!(s.st.stack[0].uncounterable);
    assert!(s.st.player(A).restricted_mana.is_empty());
}
#[test]
fn retained_mana_stays_its_color_and_does_not_offer_a_replacement() {
    let mut sc = scene();
    sc.cards(
        A,
        Battlefield,
        &["Test Ember Bank", "Test Leaf Seal", "Forest"],
    );
    let mut s = Script::new(sc.build());
    s.tap("Forest", Green);
    to(&mut s, Step::PostcombatMain);
    assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 1);
    assert_eq!(s.count(|e| matches!(e, Event::ManaConverted { .. })), 0);
}
#[test]
fn choose_one_type_for_the_whole_loss_at_each_step_and_replay() {
    let mut sc = scene();
    let ember = sc.card(A, Battlefield, "Test Ember Bank");
    sc.cards(A, Battlefield, &["Forest", "Island"]);
    let mut s = Script::new(sc.build());
    let glass = s.find(A, Battlefield, "Test Glass Bank").unwrap();
    s.tap("Forest", Green).tap("Island", Blue).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), A);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pick(
            "red",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==ember),
        );
        assert_eq!(g.st.player(A).mana_pool.amounts[Red.index()], 2);
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::ChooseReplacement);
        g.pick(
            "colorless",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==glass),
        );
        assert_eq!(g.st.player(A).mana_pool.amounts[Colorless.index()], 2);
        assert_eq!(g.st.player(A).mana_pool.total(), 2);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn firebending_mana_is_exempt_until_combat_ends() {
    let mut sc = scene();
    let attacker = sc.card(A, Battlefield, "Test Tiny Flame");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    to(&mut s, Step::EndOfCombat);
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 2);
    to(&mut s, Step::PostcombatMain);
    assert_eq!(s.st.player(A).mana_pool.amounts[Colorless.index()], 2);
}
#[test]
fn reject_other_players_zones_and_extra_instructions() {
    for bad in [
        STORE.replace("ValidPlayer$ You", "ValidPlayer$ Player"),
        STORE.replace("ActiveZones$ Battlefield", "ActiveZones$ Command"),
        STORE.replace("ReplaceType$ C", "ReplaceType$ Any"),
        STORE.replace("ReplaceType$ C", "ReplaceType$ C | ReplaceAmount$ 2"),
        STORE.replace("Replaced", "Updated"),
        STORE.replace("LoseMana", "ProduceMana"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_active_player_chooses_first_and_both_pools_change_together() {
    let mut sc = scene();
    sc.turn(B, Step::PrecombatMain);
    sc.card(B, Battlefield, "Test Glass Bank");
    let a = sc.card(A, Battlefield, "Test Ember Bank");
    let b = sc.card(B, Battlefield, "Test Ember Bank");
    sc.card(A, Battlefield, "Island");
    sc.card(B, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.tap("Forest", Green).pass().tap("Island", Blue).pass_all();
    for (p, bank) in [(B, b), (A, a)] {
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.who(), p);
        assert_eq!(s.st.player(A).mana_pool.amounts[Blue.index()], 1);
        assert_eq!(s.st.player(B).mana_pool.amounts[Green.index()], 1);
        s.pick(
            "red",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==bank),
        );
    }
    let order = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::ManaConverted {
                player,
                mana: Red,
                amount: 1,
            } => Some(*player),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(order, vec![A, B]);
}
