//! D-1784. CR 113.6m, 508.3, 603.4. The graveyard ability belongs to the card.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SONG:&str="Name:Test Pale Hymn
ManaCost:0
Types:Instant
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.IsCommander+YouOwn | Execute$ Back | TriggerZones$ Graveyard | TriggerDescription$ Text.
T:Mode$ Attacks | ValidCard$ Card.IsCommander+YouOwn | Execute$ Back | TriggerZones$ Graveyard | Secondary$ True | TriggerDescription$ Text.
SVar:Back:AB$ ChangeZone | Cost$ 1 | Defined$ Self | Origin$ Graveyard | Destination$ Hand
Oracle:Whenever a commander you own enters or attacks, you may pay {1}. If you do, return this card from your graveyard to your hand.";
const RUNNER:&str="Name:Test Echo Fox
ManaCost:2 G
Types:Creature Fox
PT:1/3
T:Mode$ AttackersDeclared | ValidAttackers$ Creature.YouCtrl+Fox | TriggerZones$ Graveyard | Execute$ Leap | Threshold$ True | TriggerDescription$ Text.
SVar:Leap:AB$ ChangeZone | Cost$ 1 G | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True | Attacking$ True
Oracle:Whenever you attack with one or more Foxes, if your graveyard has seven or more cards, you may pay {1}{G}. If you do, return this card from your graveyard to the battlefield tapped and attacking.";
const FOX: &str = "Name:Test Shy Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const OWL: &str =
    "Name:Test Pale Owl\nManaCost:0\nTypes:Legendary Creature Bird\nPT:2/2\nK:Haste\nOracle:Haste";
const CLEAR: &str = "Name:Test Pale Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[card, FOX, OWL, CLEAR], &[]),
        1784,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
        sc.cards(p, Battlefield, &["Forest", "Forest"]);
        sc.card(p, Hand, "Test Pale Wind");
    }
    sc
}
fn pay(s: &mut Script, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("optional payment", |_, o| {
        if yes {
            matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    })
    .pay();
}
fn declare(s: &mut Script, attack: &[(ObjectId, PlayerId)]) {
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    for &(attacker, defender) in attack {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
}
#[test]
fn entry_and_attack_are_separate_payment_opportunities_for_the_same_card() {
    let mut sc = scene(SONG);
    let hymn = sc.card(A, Graveyard, "Test Pale Hymn");
    sc.card(B, Graveyard, "Test Pale Hymn");
    sc.commander(A, Hand, "Test Pale Owl");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(hymn)).join(" ");
    assert!(
        text.contains("enters or attacks") && text.contains("graveyard"),
        "{text}"
    );
    s.cast("Test Pale Owl").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.who(), A);
    pay(&mut s, false);
    let owl = s.find(A, Battlefield, "Test Pale Owl").unwrap();
    declare(&mut s, &[(owl, B)]);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pay(g, true);
        assert!(g.find(A, Hand, "Test Pale Hymn").is_some());
        assert!(g.find(B, Graveyard, "Test Pale Hymn").is_some());
        assert!(!g.st.still_there(hymn));
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_stolen_commander_is_still_its_owners_commander() {
    let mut sc = scene(SONG);
    sc.card(A, Graveyard, "Test Pale Hymn");
    sc.card(B, Graveyard, "Test Pale Hymn");
    let enemy = sc.commander(B, Battlefield, "Test Pale Owl");
    sc.st.objects.get_mut(&enemy).unwrap().controller = A;
    let mut s = Script::new(sc.build());
    declare(&mut s, &[(enemy, C)]);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.who(), B);
    pay(&mut s, true);
    assert!(s.find(B, Hand, "Test Pale Hymn").is_some());
}
fn run(total: usize, matching: bool) -> Script {
    let mut sc = scene(RUNNER);
    let card = sc.card(A, Graveyard, "Test Echo Fox");
    sc.card(A, Graveyard, "Test Shy Fox");
    for _ in 2..total {
        sc.card(A, Graveyard, "Forest");
    }
    sc.card(B, Graveyard, "Test Echo Fox");
    for _ in 1..7 {
        sc.card(B, Graveyard, "Forest");
    }
    let first = sc.card(
        A,
        Battlefield,
        if matching {
            "Test Shy Fox"
        } else {
            "Test Pale Owl"
        },
    );
    let other = sc.card(A, Battlefield, "Test Shy Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("seven") && text.contains("tapped and attacking"),
        "{text}"
    );
    let mut attackers = vec![(first, B)];
    if matching {
        attackers.push((other, C));
    }
    declare(&mut s, &attackers);
    s
}
#[test]
fn one_trigger_for_a_split_attack_and_a_new_defender_for_the_entrant() {
    let mut s = run(7, true);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    pay(&mut s, true);
    let fox = s.find(A, Battlefield, "Test Echo Fox").unwrap();
    assert!(s.st.object(fox).tapped);
    assert_eq!(s.kind(), ChoiceKind::ChooseDefender { attacker: fox });
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("defender", |_, o| {
            *o == OptionDesc::Attack {
                attacker: fox,
                defender: C,
            }
        });
        assert!(g.st.stack.is_empty());
        assert!(
            g.st.combat
                .as_ref()
                .unwrap()
                .attackers
                .iter()
                .any(|a| a.attacker == fox && a.defender == C)
        );
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn threshold_is_rechecked_before_payment_and_only_declared_attackers_count() {
    for (n, matching) in [(7, false), (6, true)] {
        let s = run(n, matching);
        assert!(s.st.stack.is_empty());
    }
    let mut s = run(7, true);
    let other = s.find(A, Graveyard, "Test Shy Fox").unwrap();
    s.pass()
        .cast("Test Pale Wind")
        .target_object(other)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Graveyard, "Test Echo Fox").is_some());
}
#[test]
fn decline_or_an_absent_source_cannot_return_a_card() {
    for absent in [false, true] {
        let mut s = run(8, true);
        if absent {
            let id = s.find(A, Graveyard, "Test Echo Fox").unwrap();
            s.pass().cast("Test Pale Wind").target_object(id).pass_all();
        }
        s.pass_all();
        pay(&mut s, absent);
        assert!(s.find(A, Battlefield, "Test Echo Fox").is_none());
        assert!(
            s.find(A, if absent { Exile } else { Graveyard }, "Test Echo Fox")
                .is_some()
        );
    }
}
#[test]
fn invalid_graveyard_combinations_are_not_dropped() {
    for bad in [
        SONG.replace(
            "Attacks | ValidCard$ Card.IsCommander+YouOwn",
            "Attacks | ValidCard$ Creature",
        ),
        RUNNER.replace("Threshold$ True", "Threshold$ False"),
        RUNNER.replace("Tapped$ True", "Tapped$ False"),
        RUNNER.replace("YouCtrl+Fox", "OppCtrl+Fox"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1872. Count only creatures actually declared in this combat.
const LEAPER: &str = "Name:Test Hill Hare\nManaCost:G\nTypes:Creature Rabbit\nPT:1/1\n\
T:Mode$ AttackersDeclared | ValidAttackers$ Creature | ValidAttackersAmount$ GE3 | Execute$ Bound | TriggerZones$ Graveyard | AttackingPlayer$ You | TriggerDescription$ Text.\n\
SVar:Bound:AB$ ChangeZone | Cost$ G G | Defined$ Self | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True | Attacking$ True | WithCountersType$ P1P1 | WithCountersAmount$ 1\n\
Oracle:Whenever you attack with three or more creatures, you may pay {G}{G}. If you do, return this card from your graveyard to the battlefield tapped and attacking with a +1/+1 counter on it.";
const REMOVE: &str = "Name:Test Cold Snap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Rich Soil\nManaCost:1\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn leaper(n: usize) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LEAPER, REMOVE, DOUBLE, FOX, CLEAR], &[]),
        1872,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Graveyard, "Test Hill Hare");
    }
    sc.card(B, Hand, "Test Cold Snap");
    sc.card(B, Hand, "Test Pale Wind");
    sc.cards(A, Battlefield, &["Forest", "Forest", "Test Rich Soil"]);
    let entrants = (0..n)
        .map(|i| {
            (
                sc.card(A, Battlefield, "Test Shy Fox"),
                if i % 2 == 0 { B } else { C },
            )
        })
        .collect::<Vec<_>>();
    let mut s = Script::new(sc.build());
    let card = s.find(A, Graveyard, "Test Hill Hare").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("three or more creatures")
            && text.contains("return this card from your graveyard to the battlefield")
            && text.contains("tapped and attacking with a +1/+1 counter"),
        "{text}"
    );
    declare(&mut s, &entrants);
    (s, entrants[0].0)
}
#[test]
fn cr_508_3c_count_at_declaration_not_when_the_graveyard_trigger_resolves() {
    for n in 1..=4 {
        let (s, _) = leaper(n);
        assert_eq!(s.st.stack.len(), usize::from(n >= 3));
    }
    let (mut s, first) = leaper(3);
    s.pass()
        .cast("Test Cold Snap")
        .target_object(first)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, A));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pay(g, true);
        let hare = g.find(A, Battlefield, "Test Hill Hare").unwrap();
        assert!(g.st.object(hare).tapped);
        assert_eq!(
            g.st.object(hare)
                .counters_of(card_model::CounterKind::PlusOne),
            2
        );
        assert_eq!(g.kind(), ChoiceKind::ChooseDefender { attacker: hare });
        g.pick("new defender", |_, o| {
            *o == OptionDesc::Attack {
                attacker: hare,
                defender: C,
            }
        });
        assert!(
            g.st.combat
                .as_ref()
                .unwrap()
                .attackers
                .iter()
                .any(|a| a.attacker == hare && a.defender == C)
        );
        assert_eq!(
            g.count(
                |e| matches!(e,engine_core::Event::AttackerDeclared{attacker,..} if *attacker==hare)
            ),
            0
        );
        assert!(g.st.stack.is_empty());
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_unpaid_or_departed_graveyard_card_receives_no_counters() {
    for absent in [false, true] {
        let (mut s, _) = leaper(3);
        if absent {
            let card = s.find(A, Graveyard, "Test Hill Hare").unwrap();
            s.pass()
                .cast("Test Pale Wind")
                .target_object(card)
                .pass_all();
        }
        s.pass_all();
        pay(&mut s, absent);
        assert!(s.find(A, Battlefield, "Test Hill Hare").is_none());
        let id = s
            .find(A, if absent { Exile } else { Graveyard }, "Test Hill Hare")
            .unwrap();
        assert_eq!(
            s.st.object(id)
                .counters_of(card_model::CounterKind::PlusOne),
            0
        );
    }
}
#[test]
fn reject_bad_amounts_wrong_attackers_or_unchecked_entry_modifiers() {
    assert!(forge_test_blockers(LEAPER).is_empty());
    for bad in [
        LEAPER.replace("GE3", "LT3"),
        LEAPER.replace("GE3", "GE0"),
        LEAPER.replace("AttackingPlayer$ You", "AttackingPlayer$ Opponent"),
        LEAPER.replace("ValidAttackers$ Creature", "ValidAttackers$ Creature.Fox"),
        LEAPER.replace("WithCountersAmount$ 1", "WithCountersAmount$ 0"),
        LEAPER.replace("Tapped$ True", "Tapped$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
