//! D-2233. See docs/rules-notes/d2233-cast-or-token.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HOST:&str="Name:Test Quay Ledger
ManaCost:2
Types:Artifact
T:Mode$ DamageDoneOnce | ValidSource$ Scout.YouCtrl,Pirate.YouCtrl,Rogue.YouCtrl | TriggerZones$ Battlefield | ValidTarget$ Player | CombatDamage$ True | Execute$ Exile
SVar:Exile:DB$ Dig | Defined$ TriggeredTarget | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Offer
SVar:Offer:DB$ Play | Defined$ Remembered | ValidSA$ Spell | Optional$ True | ForgetPlayed$ True | SubAbility$ Fallback
SVar:Fallback:DB$ Token | TokenScript$ test_quay_coin | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GT0 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
T:Mode$ SpellCast | ValidCard$ Card.YouDontOwn | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Mark
SVar:Mark:DB$ PutCounterAll | ValidCards$ Scout.YouCtrl,Pirate.YouCtrl,Rogue.YouCtrl | CounterType$ P1P1 | CounterNum$ 1
Oracle:Text.";
const SCOUT: &str = "Name:Test Bell Scout\nManaCost:2\nTypes:Creature Scout\nPT:1/2\nOracle:";
const PIRATE: &str = "Name:Test Bell Pirate\nManaCost:2\nTypes:Creature Pirate\nPT:1/2\nOracle:";
const SPELL: &str = "Name:Test Quay Cat\nManaCost:U\nTypes:Creature Cat\nPT:2/1\nOracle:";
const TOKEN: (&str, &str) = (
    "test_quay_coin",
    "Name:Test Quay Coin\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:",
);
fn damage(top: Option<&str>, island: bool, split: bool) -> (Script, [ObjectId; 2]) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HOST, SCOUT, PIRATE, SPELL], &[TOKEN]),
        2233,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.library(A, "Forest", 8);
    sc.library(C, "Forest", 8);
    if let Some(top) = top {
        sc.card(B, Library, top);
    }
    sc.card(A, Battlefield, if island { "Island" } else { "Forest" });
    let host = sc.card(A, Battlefield, "Test Quay Ledger");
    let attackers = [
        sc.card(A, Battlefield, "Test Bell Scout"),
        sc.card(A, Battlefield, "Test Bell Pirate"),
    ];
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        words.contains("cast it") && words.contains("create"),
        "{words}"
    );
    s.pass_all();
    for (attacker, defender) in attackers.into_iter().zip([B, if split { C } else { B }]) {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    assert_eq!(s.st.stack.len(), if split { 2 } else { 1 });
    (s, attackers)
}
fn tokens(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::TokenCreated { .. }))
}

#[test]
fn cr_608_2g_paid_creature_spell_during_combat_puts_cast_trigger_above_it() {
    let (mut s, attackers) = damage(Some("Test Quay Cat"), true, false);
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    let cat = s.find(B, Exile, "Test Quay Cat").unwrap();
    assert_eq!(s.options(), [OptionDesc::Card { card: cat }]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0])).pay();
        assert_eq!(tokens(g), 0);
        assert_eq!(g.st.stack.len(), 2);
        for id in attackers {
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 0);
        }
        g.pass_all();
        for id in attackers {
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 1);
        }
        g.pass_all();
        let permanent = g.find(B, Battlefield, "Test Quay Cat").unwrap();
        assert_eq!(g.st.object(permanent).controller, A);
        assert_eq!(g.st.object(permanent).spent_to_cast.total(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_118_12_declining_or_being_unable_to_cast_creates_one_token() {
    for (top, mana) in [
        (Some("Test Quay Cat"), true),
        (Some("Test Quay Cat"), false),
        (Some("Island"), true),
        (None, true),
    ] {
        let (mut s, attackers) = damage(top, mana, false);
        s.pass_all();
        if mana && top == Some("Test Quay Cat") {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(tokens(&s), 1, "{top:?} {mana}");
        assert!(s.find(A, Battlefield, "Test Quay Coin").is_some());
        assert_eq!(s.st.zones.exile.len(), usize::from(top.is_some()));
        for id in attackers {
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
        }
        assert!(!s.can_cast("Test Quay Cat"));
    }
}

#[test]
fn cr_603_2c_two_players_receive_independent_cast_decisions() {
    let (mut s, _) = damage(Some("Test Quay Cat"), true, true);
    while !s.st.stack.is_empty() {
        s.pass_all();
        if matches!(s.kind(), ChoiceKind::PlayNow { .. }) {
            s.respond(Response::Pick(vec![0])).pay();
        }
    }
    assert_eq!(tokens(&s), 1);
    assert!(s.find(B, Battlefield, "Test Quay Cat").is_some());
    assert!(s.find(C, Exile, "Forest").is_some());
}
#[test]
fn differing_conditions_and_extra_effects_stay_blocked() {
    assert_eq!(forge_test_blockers(HOST), ["token:test_quay_coin"]);
    let tokens = [(TOKEN.0.to_owned(), TOKEN.1.to_owned())];
    for bad in [
        HOST.replace("ForgetPlayed$ True", "ForgetPlayed$ False"),
        HOST.replace("GT0", "EQ0"),
        HOST.replace("DigNum$ 1", "DigNum$ 2"),
        HOST.replace("ValidSA$ Spell", "ValidSA$ Spell | WithoutManaCost$ True"),
        HOST.replace(
            "TokenScript$ test_quay_coin",
            "TokenScript$ test_quay_coin | TokenAmount$ 2",
        ),
    ] {
        let lib = card_db::forge::Library::build(&[("test".into(), bad.clone())], &tokens, None);
        assert_eq!(lib.unreadable, 0);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
