//! D-1001. See docs/rules-notes/d1001-granted-suspend.md.
use card_model::{CardDefId, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Copper Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/1\nOracle:";
const WAIT: &str = "Name:Test Copper Gong\nManaCost:0\nTypes:Instant\n\
 A:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | Destination$ Exile | RememberCountered$ True | SubAbility$ Load | SpellDescription$ Text.\n\
 SVar:Load:DB$ PutCounter | Defined$ Remembered | CounterType$ TIME | CounterNum$ 1 | SubAbility$ Grant";
const HIDE: &str = "Name:Test Copper Fog\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | WithCountersType$ TIME | WithCountersAmount$ 1 | SubAbility$ Grant | SpellDescription$ Text.";
const GRANT: &str = "SVar:Grant:DB$ Pump | Defined$ Remembered | ConditionDefined$ Remembered | ConditionPresent$ Card.withoutSuspend | KW$ Suspend | PumpZone$ Exile | Duration$ Permanent | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const ADJUST: &str = "Name:Test Copper Tick\nManaCost:0\nTypes:Instant\n\
 A:SP$ AddOrRemoveCounter | ValidTgts$ Permanent.inZoneBattlefield,Card.suspended | TgtZone$ Battlefield,Exile | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Copper Bell\nManaCost:0\nTypes:Artifact\n\
 A:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Instant.YouCtrl,Sorcery.YouCtrl | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell you control. You may choose new targets for the copy.";
const LIFE: &str = "Name:Test Copper Spark\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
fn game(fox: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[
                fox,
                ADJUST,
                ECHO,
                LIFE,
                &format!("{WAIT}\n{GRANT}"),
                &format!("{HIDE}\n{GRANT}"),
            ],
            &[],
        ),
        1001,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn upkeep(s: &mut Script, player: PlayerId) {
    for _ in 0..100 {
        if s.st.turn.active == player
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("missing upkeep")
}
#[test]
fn a_countered_spell_gets_one_pair_of_triggers_then_returns_as_a_new_spell() {
    for printed in [false, true] {
        let fox = if printed {
            FOX.replace("Oracle:", "K:Suspend:4:3\nOracle:")
        } else {
            FOX.into()
        };
        let mut sc = game(&fox);
        sc.card(A, Hand, "Test Copper Fox");
        let counter = sc.card(B, Hand, "Test Copper Gong");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(counter)).join(" ");
        assert!(
            text.contains("Counter target spell")
                && text.contains("time counter")
                && text.contains("gains suspend"),
            "{text}"
        );
        s.cast("Test Copper Fox");
        let spell = s.st.stack[0].id;
        s.pass()
            .cast("Test Copper Gong")
            .target_object(spell)
            .pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::Countered{object} if *object==spell)),
            1
        );
        assert!(s.st.stack.is_empty());
        let id = s.find(A, Exile, "Test Copper Fox").unwrap();
        assert_eq!(s.st.object(id).counters_of(CounterKind::TIME), 1);
        let view = player_view(&s.st, B);
        assert_eq!(
            view.exile[0]
                .granted
                .iter()
                .filter(|id| id.card == CardDefId::SUSPEND)
                .count(),
            if printed { 0 } else { 2 }
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            upkeep(g, B);
            assert!(g.st.stack.is_empty());
            upkeep(g, A);
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.stack[0].controller, A);
            g.pass_all();
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert_eq!(g.options(), [OptionDesc::Card { card: id }]);
            g.respond(Response::Pick(vec![0]));
            let new = g.st.stack[0].id;
            assert_ne!(new, spell);
            assert!(chars(&g.st, new).has(Keyword::Haste));
            g.pass_all();
            let fox = g.find(A, Battlefield, "Test Copper Fox").unwrap();
            assert!(chars(&g.st, fox).has(Keyword::Haste));
            assert!(
                chars(&g.st, fox)
                    .abilities
                    .iter()
                    .all(|a| a.card != CardDefId::SUSPEND)
            );
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn an_uncounterable_spell_does_not_move_or_gain_suspend() {
    let mut sc=game(&FOX.replace("Oracle:","R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nOracle:Text."));
    sc.card(A, Hand, "Test Copper Fox");
    sc.card(B, Hand, "Test Copper Gong");
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Fox")
        .pass()
        .cast("Test Copper Gong")
        .target("Test Copper Fox")
        .pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
    s.pass_all();
    let fox = s.find(A, Battlefield, "Test Copper Fox").unwrap();
    assert!(s.st.object(fox).counters.is_empty());
    assert!(!chars(&s.st, fox).has(Keyword::Haste));
}
#[test]
fn a_permanent_can_be_exiled_then_its_owner_can_decline_the_play() {
    let mut sc = game(FOX);
    let old = sc.card(B, Battlefield, "Test Copper Fox");
    sc.card(A, Hand, "Test Copper Fog");
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Fog").target_object(old).pass_all();
    let id = s.find(B, Exile, "Test Copper Fox").unwrap();
    upkeep(&mut s, B);
    s.pass_all().pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.object(id).zone, Exile);
    assert_eq!(s.st.object(id).counters_of(CounterKind::TIME), 0);
    upkeep(&mut s, A);
    upkeep(&mut s, B);
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_land_played_from_suspend_spends_the_turns_land_play() {
    let mut sc = game(FOX);
    let old = sc.card(B, Battlefield, "Forest");
    sc.card(A, Hand, "Test Copper Fog");
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Fog").target_object(old).pass_all();
    upkeep(&mut s, B);
    s.pass_all().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(B, Battlefield, "Forest").is_some());
    assert_eq!(s.st.player(B).lands_played_this_turn, 1);
}
#[test]
fn removing_the_last_counter_on_an_opponents_turn_cannot_play_a_land() {
    let mut sc = game(FOX);
    let old = sc.card(B, Battlefield, "Forest");
    sc.cards(A, Hand, &["Test Copper Fog", "Test Copper Tick"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Fog").target_object(old).pass_all();
    let id = s.find(B, Exile, "Forest").unwrap();
    s.cast("Test Copper Tick")
        .target_object(id)
        .pass_all()
        .pick("remove", |_, o| {
            *o == OptionDesc::AdjustCounter {
                object: id,
                kind: CounterKind::TIME,
                add: false,
            }
        });
    assert_eq!(s.st.stack[0].controller, B);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(id).zone, Exile);
    assert_eq!(s.st.player(B).lands_played_this_turn, 0);
}
#[test]
fn a_countered_spell_copy_cannot_suspend_the_real_card() {
    let mut sc = game(FOX);
    sc.card(A, Battlefield, "Test Copper Bell");
    sc.card(A, Hand, "Test Copper Spark");
    sc.card(B, Hand, "Test Copper Gong");
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Spark")
        .activate("Test Copper Bell")
        .target("Test Copper Spark")
        .pass_all();
    let copy = s.st.stack[1].id;
    assert!(s.st.object(copy).spell_copy);
    s.pass()
        .cast("Test Copper Gong")
        .target_object(copy)
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.zones.exile.is_empty());
    s.pass_all();
    assert_eq!(s.st.player(A).life, 23);
    assert!(s.find(A, Graveyard, "Test Copper Spark").is_some());
}
#[test]
fn reject_other_counters_conditions_and_temporary_grants() {
    let card = format!("{WAIT}\n{GRANT}");
    for bad in [
        card.replace("CounterType$ TIME", "CounterType$ CHARGE"),
        card.replace("CounterNum$ 1", "CounterNum$ 0"),
        card.replace("Card.withoutSuspend", "Card"),
        card.replace("Duration$ Permanent", "Duration$ EndOfTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
