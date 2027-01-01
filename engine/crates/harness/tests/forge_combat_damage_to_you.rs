//! D-927. CR 101.4, 109.5, 120.4 and 701.21a.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Cloud Guard";
const GUARD: &str = "Name:Test Cloud Guard\nManaCost:0\nTypes:Creature Knight\nPT:3/4\n\
 T:Mode$ DamageDoneOnce | ValidSource$ Creature | TriggerZones$ Battlefield | ValidTarget$ You | CombatDamage$ True | Execute$ Price | TriggerDescription$ Text.\n\
 SVar:Price:DB$ Sacrifice | SacValid$ Creature.dealtCombatDamageThisTurn You | Defined$ Player.Opponent | SubAbility$ Invite\n\
 SVar:Invite:DB$ RingTemptsYou\n\
 A:AB$ Pump | Cost$ Discard<1/Card> | Defined$ Self | KW$ Indestructible | SubAbility$ Tap | SpellDescription$ Text.\n\
 SVar:Tap:DB$ Tap | Defined$ Self\nOracle:Text.";
const FOX: &str = "Name:Test Cloud Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/3\nOracle:Text.";
const BIRD: &str = "Name:Test Cloud Bird\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nOracle:Text.";
const MAGE: &str = "Name:Test Cloud Mage\nManaCost:0\nTypes:Creature Wizard\nPT:1/2\n\
 A:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Cloud Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BLINK: &str = "Name:Test Cloud Flicker\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | RememberChanged$ True | SubAbility$ Return | SpellDescription$ Text.\n\
 SVar:Return:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GUARD, FOX, BIRD, MAGE, TAKE, BLINK], &[]),
        927,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(B, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc
}
fn attack(s: &mut Script, targets: &[(ObjectId, PlayerId)]) {
    for _ in 0..80 {
        match s.kind() {
            ChoiceKind::Priority if !s.st.stack.is_empty() => return,
            ChoiceKind::DeclareAttackers => {
                let picks=targets.iter().filter_map(|&(id,p)|s.options().iter().position(|o|matches!(o,OptionDesc::Attack{attacker,defender} if *attacker==id&& *defender==p))).collect();
                s.respond(Response::Pick(picks));
            }
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            k => panic!("{k:?}"),
        }
    }
    panic!("no damage trigger");
}
fn tempt(s: &mut Script) {
    let id = s.find(A, Battlefield, NAME).unwrap();
    if s.kind() == ChoiceKind::ChooseRingBearer {
        s.pick("bearer", |_, o| *o == OptionDesc::Card { card: id });
    }
    assert_eq!(s.st.ring_bearer(A), Some(id));
    assert!(s.st.stack.is_empty());
}
#[test]
fn one_sacrifice_from_two_combat_sources_but_no_pinger_or_other_attacker() {
    let mut sc = scene();
    let ids = sc.cards(
        B,
        Battlefield,
        &[
            "Test Cloud Fox",
            "Test Cloud Bird",
            "Test Cloud Fox",
            "Test Cloud Mage",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("creature that dealt combat damage to you this turn"),
        "{text}"
    );
    s.activate("Test Cloud Mage")
        .target_player(A)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    attack(&mut s, &[(ids[0], A), (ids[1], A), (ids[2], C)]);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
    assert_eq!(s.options().len(), 2);
    for &id in &ids[..2] {
        assert!(s.options().contains(&OptionDesc::Card { card: id }));
    }
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pick("sacrifice", |_, o| *o == OptionDesc::Card { card: ids[1] });
        assert!(g.find(B, Graveyard, "Test Cloud Bird").is_some());
        tempt(g);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn two_opponents_each_sacrifice_after_a_control_change() {
    let mut sc = scene();
    let ids = sc.cards(B, Battlefield, &["Test Cloud Fox", "Test Cloud Bird"]);
    sc.card(C, Hand, "Test Cloud Claim");
    let mut s = Script::new(sc.build());
    attack(&mut s, &[(ids[0], A), (ids[1], A)]);
    s.pass()
        .cast("Test Cloud Claim")
        .target_object(ids[1])
        .pay()
        .pass_all()
        .pass_all();
    while s.kind() == ChoiceKind::Sacrifice {
        s.respond(Response::Pick(vec![0])).keep_graveyard_order();
    }
    assert!(s.find(B, Graveyard, "Test Cloud Fox").is_some());
    assert!(s.find(B, Graveyard, "Test Cloud Bird").is_some());
    tempt(&mut s);
}
#[test]
fn a_returning_attacker_is_ineligible_but_the_ring_still_tempts() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Test Cloud Fox");
    sc.card(B, Hand, "Test Cloud Flicker");
    let mut s = Script::new(sc.build());
    attack(&mut s, &[(id, A)]);
    s.cast("Test Cloud Flicker")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    let fresh = s.find(B, Battlefield, "Test Cloud Fox").unwrap();
    assert_ne!(fresh, id);
    tempt(&mut s);
}
#[test]
fn unsupported_recipients_and_conflicting_history_are_blocked() {
    for bad in [
        "dealtCombatDamageThisTurn",
        "dealtCombatDamageThisTurn Opponent",
        "dealtCombatDamageThisTurn You+dealtDamageThisTurn",
    ] {
        assert!(
            !forge_test_blockers(&GUARD.replace("dealtCombatDamageThisTurn You", bad)).is_empty()
        );
    }
}
