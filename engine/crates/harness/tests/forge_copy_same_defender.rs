//! D-1563. See docs/rules-notes/d1563-copy-same-defender.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Parade Mirror\nManaCost:2\nTypes:Enchantment\n\
    T:Mode$ AttackersDeclaredOneTarget | ValidAttackers$ Creature.YouCtrl | AttackedTarget$ Player | Execute$ Twin | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Twin:DB$ CopyPermanent | ValidTgts$ Creature.!token+attacking TriggeredAttackedTarget | SetPower$ 2 | SetToughness$ 1 | TokenTapped$ True | TokenAttacking$ TriggeredAttackedTarget | AtEOT$ Sacrifice\nOracle:Text.";
const FOX: &str = "Name:Test Parade Fox\nManaCost:2\nTypes:Creature Fox\nPT:3/3\nOracle:";
const BIRD: &str =
    "Name:Test Parade Bird\nManaCost:2\nTypes:Creature Bird\nPT:3/2\nK:Flying\nOracle:";
const STOP: &str = "Name:Test Parade Halt\nManaCost:0\nTypes:Instant\nA:SP$ RemoveFromCombat | ValidTgts$ Creature.attacking,Creature.blocking | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Parade Pair\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
fn attack(second: bool, double: bool) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, FOX, BIRD, STOP, DOUBLE], &[]),
        1563,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let mirror = sc.card(A, Battlefield, "Test Parade Mirror");
    if double {
        sc.card(A, Battlefield, "Test Parade Pair");
    }
    let fox = sc.card(A, Battlefield, "Test Parade Fox");
    sc.counters(fox, CounterKind::PlusOne, 3);
    let bird = sc.card(A, Battlefield, "Test Parade Bird");
    let token = sc.card(A, Battlefield, "Test Parade Bird");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    sc.card(A, Hand, "Test Parade Halt");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(mirror)).join(" ");
    assert!(
        text.contains("target nontoken creature attacking that player")
            && text.contains("attacking that player")
            && text.contains("next end step"),
        "{text}"
    );
    s.pass_all();
    for (attacker, defender) in [(fox, B), (bird, if second { C } else { B }), (token, B)] {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![1, 0]));
    }
    (s, fox, bird, token)
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}

#[test]
fn one_model_per_defender_and_all_replacement_copies_attack_that_player() {
    for double in [false, true] {
        let (mut s, fox, bird, token) = attack(true, double);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let (first, last) = if g.options() == [target(fox)] {
                (fox, bird)
            } else {
                (bird, fox)
            };
            assert_eq!(g.options(), [target(first)]);
            g.target_object(first);
            assert_eq!(g.options(), [target(last)]);
            g.target_object(last);
            assert_eq!(g.st.stack.len(), 2);
            g.pass_all().pass_all();
            assert!(g.st.stack.is_empty());
            let n = if double { 2 } else { 1 };
            let combat = g.st.combat.as_ref().unwrap();
            let copies = combat
                .attackers
                .iter()
                .filter(|a| a.attacker != token && g.st.object(a.attacker).is_token)
                .collect::<Vec<_>>();
            assert_eq!(copies.len(), n * 2);
            for attack in copies {
                let id = attack.attacker;
                let original = if attack.defender == B { fox } else { bird };
                assert!(attack.attacks_player());
                assert_eq!(g.name(id), g.name(original));
                assert!(g.st.object(id).tapped);
                let c = chars(&g.st, id);
                assert_eq!((c.power, c.toughness), (Some(2), Some(1)));
                assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 0);
            }
            assert_eq!(g.st.delayed.len(), 2);
            assert!(
                g.st.delayed
                    .iter()
                    .all(|d| d.objects.len() == n && !d.objects.contains(&token))
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn tokens_are_never_targets_and_removing_the_model_from_combat_stops_the_copy() {
    let (mut s, fox, bird, token) = attack(false, false);
    assert_eq!(s.options(), [target(fox), target(bird)]);
    s.target_object(fox)
        .cast("Test Parade Halt")
        .target_object(fox)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.delayed.is_empty());
    assert_eq!(
        s.st.objects
            .values()
            .filter(|o| o.is_token)
            .map(|o| o.id)
            .collect::<Vec<_>>(),
        [token]
    );
}

#[test]
fn reject_wrong_relationships_unrestricted_targets_and_unhandled_options() {
    for bad in [
        WATCH.replace("!token+", ""),
        WATCH.replace(
            "TokenAttacking$ TriggeredAttackedTarget",
            "TokenAttacking$ TriggeredAttacker",
        ),
        WATCH.replace("AttackedTarget$ Player", "AttackedTarget$ Planeswalker"),
        WATCH.replace("AtEOT$ Sacrifice", "AtEOT$ Sacrifice | NumCopies$ 2"),
        WATCH.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
