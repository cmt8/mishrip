//! D-433. See docs/rules-notes/d433-phase-after-proliferating.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Test Mist";
const MIST:&str="Name:Test Mist
ManaCost:0
Types:Instant
A:SP$ Proliferate | RememberPut$ True | SubAbility$ Phase | SpellDescription$ Text.
SVar:Phase:DB$ Phases | Defined$ Valid Permanent.IsRemembered+YouCtrl | AnyNumber$ True | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nK:Shroud\nOracle:Shroud";
const FIELD:&str="Name:Test Scales
ManaCost:0
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Permanent.inZoneBattlefield,Player | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceCounter | ValidSource$ You | Amount$ X
SVar:X:ReplaceCount$CounterNum/Twice
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ Opponent | ValidObject$ Permanent.inZoneBattlefield,Player | ReplaceWith$ Less | Description$ Text.
SVar:Less:DB$ ReplaceCounter | ValidSource$ Opponent | Amount$ Y
SVar:Y:ReplaceCount$CounterNum/HalfDown
Oracle:Text.";
const AURA: &str = "Name:Test Cloak\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 1 | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MIST, FOX, FIELD, AURA], &[]),
        433,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, SPELL);
    sc
}
#[test]
fn cr_701_34a_second_choice_excludes_unselected_cards_opponents_and_players() {
    let mut sc = scene();
    let mine = sc.cards(A, Battlefield, &["Test Fox", "Forest", "Forest"]);
    let theirs = sc.card(B, Battlefield, "Test Fox");
    let cloak = sc.card(B, Battlefield, "Test Cloak");
    sc.attach(cloak, mine[0]);
    for id in [mine[0], mine[1], mine[2], theirs] {
        sc.counters(id, CounterKind::PlusOne, 1);
    }
    sc.counters(mine[0], CounterKind::STUN, 1);
    let mut st = sc.build();
    st.players[B.index()]
        .counters
        .insert(CounterKind::POISON, 1);
    let mut s = Script::new(st);
    s.cast(SPELL).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Proliferate);
    assert_eq!(s.options().len(), 5);
    s.respond(Response::Pick(vec![0, 2, 3, 4]));
    assert_eq!(s.kind(), ChoiceKind::PhaseOut);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: mine[0] },
            OptionDesc::Card { card: mine[2] }
        ]
    );
    assert_eq!(s.st.object(mine[0]).counters_of(CounterKind::STUN), 2);
    assert_eq!(s.st.object(theirs).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.st.player(B).counters_of(CounterKind::POISON), 2);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.object(cloak).zone, PhasedOut);
        assert_eq!(g.st.object(mine[0]).zone, PhasedOut);
        assert_eq!(g.st.object(mine[2]).zone, Battlefield);
        assert_eq!(g.st.object(mine[0]).counters_of(CounterKind::PlusOne), 2);
        assert_eq!(g.count(|e| matches!(e, Event::PhasedOut { .. })), 1);
        let text = rules_text(g.st.card_def(g.find(A, Graveyard, SPELL).unwrap())).join(" ");
        assert!(
            text.contains("any number of permanents you control") && text.contains("phase out"),
            "{text}"
        );
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_614_6_replacement_to_zero_cannot_unlock_phasing() {
    for (p, n) in [(A, 3), (B, 1)] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Forest");
        sc.counters(id, CounterKind::PlusOne, 1);
        sc.card(p, Battlefield, "Test Scales");
        let mut s = Script::new(sc.build());
        s.cast(SPELL)
            .pay()
            .pass_all()
            .respond(Response::Pick(vec![0]));
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), n);
        if n > 1 {
            assert_eq!(s.kind(), ChoiceKind::PhaseOut);
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.object(id).zone, Battlefield);
    }
}
#[test]
fn no_follow_up_when_the_player_selected_nothing() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Forest");
    sc.counters(id, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.cast(SPELL)
        .pay()
        .pass_all()
        .respond(Response::Pick(vec![]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
}
#[test]
fn refuse_other_memory_shapes_and_unread_fields() {
    for (a, b) in [
        ("RememberPut$ True", "RememberPut$ False"),
        ("AnyNumber$ True", "AnyNumber$ False"),
        ("YouCtrl", "OppCtrl"),
        ("Proliferate", "Proliferate | Amount$ 2"),
        (
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Phase",
        ),
    ] {
        assert!(!forge_test_blockers(&MIST.replace(a, b)).is_empty(), "{b}");
    }
}
