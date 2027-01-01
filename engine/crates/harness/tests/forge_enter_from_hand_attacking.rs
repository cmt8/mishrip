//! D-934. CR 508.4, 603.4 and 608.2a–b,h.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Wind Adept";
const ADEPT: &str = "Name:Test Wind Adept\nManaCost:0\nTypes:Legendary Creature Ninja\nPT:2/3\nK:Ninjutsu:1\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self+attacking | Origin$ Hand | Destination$ Battlefield | Execute$ Make | TriggerDescription$ When CARDNAME enters from your hand, if it's attacking, make a copy.\n\
 SVar:Make:DB$ CopyPermanent | ValidTgts$ Creature.Other+attacking | TokenTapped$ True | TokenAttacking$ True\n\
 Oracle:Ninjutsu {1}\\nWhen Test Wind Adept enters from your hand, if it's attacking, create a token that's a copy of another target attacking creature. It enters tapped and attacking.";
const FOX: &str = "Name:Test Wind Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/3\nOracle:";
const KILL: &str = "Name:Test Wind Squall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Wind Calm\nManaCost:0\nTypes:Instant\nA:SP$ RemoveFromCombat | ValidTgts$ Creature.attacking,Creature.blocking | SpellDescription$ Text.\nOracle:Text.";
fn scene(adept: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[adept, FOX, KILL, OUT, PUT], &[]),
        934,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.cards(A, Hand, &["Test Wind Squall", "Test Wind Calm"]);
    sc.card(A, Battlefield, "Island");
    sc
}
fn ready(command: bool) -> (Script, ObjectId) {
    let variant = ADEPT
        .replace("K:Ninjutsu:1", "K:Ninjutsu:1:Commander")
        .replace("Oracle:Ninjutsu", "Oracle:Commander ninjutsu");
    let mut sc = scene(if command { &variant } else { ADEPT });
    if command {
        sc.commander(A, Command, NAME);
    } else {
        sc.card(A, Hand, NAME);
    }
    let ids = sc.cards(A, Battlefield, &["Test Wind Fox"; 2]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    for &id in &ids {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: B,
            }
        });
    }
    s.pass_all()
        .activate(NAME)
        .pay()
        .pick("return", |_, o| *o == OptionDesc::Card { card: ids[0] })
        .pass_all();
    (s, ids[1])
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| s.st.object(*id).is_token)
        .collect()
}
#[test]
fn choose_another_attacker_and_assign_the_copy_a_different_defender() {
    let (mut s, fox) = ready(false);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("from your hand") && text.contains("attacking"),
        "{text}"
    );
    assert_eq!(s.options().len(), 1);
    s.target_object(fox).pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pick("attack C", |_, o| {
            matches!(o, OptionDesc::Attack { defender: C, .. })
        });
        let ids = tokens(g);
        assert_eq!(ids.len(), 1);
        assert_eq!(g.name(ids[0]), "Test Wind Fox");
        assert!(g.st.object(ids[0]).tapped);
        assert_eq!(g.st.player(A).attackers_declared_this_turn.len(), 2);
        let combat = g.st.combat.as_ref().unwrap();
        assert_eq!(combat.attackers.len(), 3);
        assert!(
            combat
                .attackers
                .iter()
                .any(|a| a.attacker == ids[0] && a.defender == C)
        );
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn check_the_source_again_and_keep_its_last_attack_only_if_absent() {
    for effect in ["kill", "out", "out then kill", "target out", "target dead"] {
        let (mut s, fox) = ready(false);
        let source = s.find(A, Battlefield, NAME).unwrap();
        s.target_object(fox);
        let target = if effect.starts_with("target") {
            fox
        } else {
            source
        };
        if effect.contains("out") {
            s.cast("Test Wind Calm")
                .target_object(target)
                .pay()
                .pass_all();
        }
        if effect.contains("kill") || effect.contains("dead") {
            s.cast("Test Wind Squall")
                .target_object(target)
                .pay()
                .pass_all();
        }
        assert_eq!(s.st.stack.len(), 1);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            if effect == "kill" {
                g.pick("attack B", |_, o| {
                    matches!(o, OptionDesc::Attack { defender: B, .. })
                });
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(tokens(g).len(), usize::from(effect == "kill"), "{effect}");
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn attacking_from_the_command_zone_and_casting_from_hand_do_not_qualify() {
    let (s, _) = ready(true);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 2);
    let mut sc = scene(ADEPT);
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
    assert!(s.st.stack.is_empty());
}
#[test]
fn ambiguous_combat_and_entry_conditions_remain_blocked() {
    for bad in [
        ADEPT.replace("Origin$ Hand", "Origin$ Any"),
        ADEPT.replace("Card.Self+attacking", "Card.Self+attacking+tapped"),
        ADEPT.replace("from your hand", "from a hand"),
        ADEPT.replacen("if it's attacking,", "", 1),
        ADEPT.replace(
            "Execute$ Make",
            "Execute$ Make | IsPresent$ Creature.YouCtrl",
        ),
        ADEPT.replace("TokenAttacking$ True", "TokenAttacking$ TriggeredDefender"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
const PUT: &str = "Name:Test Wind Call\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:You may put a creature card from your hand onto the battlefield.";
#[test]
fn entering_during_combat_from_hand_does_not_suffice_when_an_attacker_is_available() {
    let mut sc = scene(ADEPT);
    let ninja = sc.card(A, Hand, NAME);
    sc.card(A, Hand, "Test Wind Call");
    sc.card(A, Battlefield, "Test Wind Fox");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("defender", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    s.cast("Test Wind Call")
        .pay()
        .pass_all()
        .pick("enter", |_, o| *o == OptionDesc::Card { card: ninja });
    assert!(s.find(A, Battlefield, NAME).is_some());
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
}
