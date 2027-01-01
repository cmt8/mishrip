//! D-1288. See docs/rules-notes/d1288-enter-blocking.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SENTINEL: &str = "Name:Test Kestrel Keeper\nManaCost:3 W\nTypes:Creature Bird Soldier\nPT:2/4\nK:Flying\n\
T:Mode$ AttackerBlocked | ValidCard$ Creature | ValidBlocker$ Card.Self | Execute$ More | TriggerDescription$ Text.\n\
SVar:More:DB$ Token | TokenScript$ w_2_2_test_chick | TokenOwner$ You | TokenBlocking$ TriggeredAttacker\nOracle:Flying";
const TOKEN: (&str, &str) = (
    "w_2_2_test_chick",
    "Name:Test Chick\nManaCost:no cost\nColors:white\nTypes:Creature Bird\nPT:2/2\n\
T:Mode$ Blocks | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 8\nOracle:Text.",
);
const DOUBLE: &str = "Name:Test Twin Nest\nManaCost:4\nTypes:Enchantment\n\
R:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const BIRD: &str = "Name:Test Storm Roc\nManaCost:2 U\nTypes:Creature Bird\nPT:0/4\nK:Flying\n\
T:Mode$ AttackerBlockedByCreature | ValidCard$ Card.Self | ValidBlocker$ Creature | Execute$ Each | TriggerDescription$ Text.\n\
T:Mode$ AttackerBlocked | ValidCard$ Card.Self | Execute$ First | TriggerDescription$ Text.\n\
SVar:Each:DB$ GainLife | LifeAmount$ 1\nSVar:First:DB$ GainLife | LifeAmount$ 4\nOracle:Flying";
const END: &str = "Name:Test Gust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Narrow Gorge\nManaCost:2\nTypes:Artifact\nS:Mode$ BlockRestrict | MaxBlockers$ 1 | Description$ Text.\nOracle:Text.";
fn order(s: &mut Script) {
    while s.kind() == ChoiceKind::OrderTriggers {
        let n = s.options().len();
        s.respond(Response::Order((0..n).collect()));
    }
}
fn setup(double: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SENTINEL, DOUBLE, BIRD, END, LIMIT], &[TOKEN]),
        1288,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    if double {
        sc.card(B, Battlefield, "Test Twin Nest");
    }
    sc.card(A, Battlefield, "Test Narrow Gorge");
    sc.card(A, Hand, "Test Gust");
    let attacker = sc.card(A, Battlefield, "Test Storm Roc");
    let blocker = sc.card(B, Battlefield, "Test Kestrel Keeper");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(blocker)).join(" ");
    assert!(text.contains("blocking that creature"), "{text}");
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all()
        .pick("block", |_, o| {
            *o == OptionDesc::Block { attacker, blocker }
        });
    order(&mut s);
    assert_eq!(s.st.stack.len(), 3);
    (s, attacker, blocker)
}
fn settle(s: &mut Script) {
    for _ in 0..15 {
        order(s);
        if s.st.stack.is_empty() {
            return;
        }
        s.pass_all();
    }
    panic!("unresolved triggers");
}
#[test]
fn the_new_blockers_ignore_flying_and_the_declaration_limit_and_deal_damage() {
    for double in [false, true] {
        let (mut s, attacker, blocker) = setup(double);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        let n = if double { 2 } else { 1 };
        for g in [&mut s, &mut copy] {
            settle(g);
            let attack = &g.st.combat.as_ref().unwrap().attackers[0];
            assert_eq!(attack.attacker, attacker);
            assert_eq!(attack.blockers.len(), 1 + n);
            assert!(attack.blocked);
            assert_eq!(attack.blockers[0], blocker);
            for &token in &attack.blockers[1..] {
                assert_eq!(g.name(token), "Test Chick");
                assert!(!g.st.player(B).blockers_declared_this_turn.contains(&token));
            }
            assert!(
                g.st.player(B)
                    .blockers_declared_this_turn
                    .contains(&blocker)
            );
            // Once for becoming blocked, then once per actual blocker.
            assert_eq!(g.st.player(A).life, 45 + n as i32);
            assert_eq!(g.st.player(B).life, 40);
            g.pass_all();
            assert!(g.find(A, Graveyard, "Test Storm Roc").is_some());
        }
        assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::EnteredBlocking { .. })), n);
        assert_eq!(&s.events[mark..], copy.events);
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn a_removed_attacker_does_not_prevent_creation_and_a_removed_blocker_can_still_supply_help() {
    for gone in [true, false] {
        let (mut s, attacker, blocker) = setup(false);
        s.cast("Test Gust")
            .target_object(if gone { attacker } else { blocker })
            .pay()
            .pass_all();
        settle(&mut s);
        let chick = s.find(B, Battlefield, "Test Chick").unwrap();
        let attacks = &s.st.combat.as_ref().unwrap().attackers;
        if gone {
            assert!(attacks.is_empty());
            assert_eq!(s.count(|e| matches!(e, Event::EnteredBlocking { .. })), 0);
        } else {
            assert_eq!(attacks[0].blockers, vec![chick]);
            assert_eq!(s.st.player(A).life, 46);
        }
        assert_eq!(s.st.player(B).life, 40);
    }
}
#[test]
fn unrelated_blockers_and_other_token_parameters_require_their_own_support() {
    for (old, new) in [
        ("TriggeredAttacker", "TriggeredBlocker"),
        ("TokenOwner$ You", "TokenOwner$ Opponent"),
        ("ValidBlocker$ Card.Self", "ValidBlocker$ Creature"),
        ("TokenOwner$ You", "TokenOwner$ You | TokenTapped$ True"),
        ("TokenOwner$ You", "TokenOwner$ You | TokenAmount$ 2"),
    ] {
        let bad = SENTINEL.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
