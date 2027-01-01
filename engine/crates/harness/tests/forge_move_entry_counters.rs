//! D-999. See docs/rules-notes/d999-move-entry-counters.md.
use card_model::{CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Shale Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/3\nOracle:";
const CALL: &str = "Name:Test Shale Call\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | WithCountersType$ FINALITY | ChangeType$ Creature.YouOwn | ChangeNum$ 1 | Hidden$ True | Mandatory$ True | SpellDescription$ Text.\nOracle:Return one creature card from your graveyard with a finality counter.";
const KILL: &str = "Name:Test Shale Doom\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GATE: &str = "Name:Test Shale Gate\nManaCost:0\nTypes:Artifact\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen | Description$ Text.\nOracle:Creature cards in graveyards and libraries can't enter the battlefield.";
const BOTH: &str = "Name:Test Shale Pair\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Permanent.YouOwn | WithCountersType$ Lifelink,Vigilance | SpellDescription$ Text.\nOracle:Return target permanent card from your graveyard with two counters.";
const SCHOOL: &str = "Name:Test Shale Lesson\nManaCost:0\nTypes:Enchantment Class\n\
 K:Class:2:0:AddTrigger$ Study\n\
 K:Class:3:0:AddStaticAbility$ Practice\n\
 SVar:Practice:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\n\
 SVar:Study:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | ValidPlayer$ You | Execute$ Pay | TriggerDescription$ Text.\n\
 SVar:Pay:AB$ ChangeZone | Cost$ Sac<2/Permanent.Other+nonLand/other nonland permanent> | Origin$ Graveyard | Destination$ Battlefield | WithCountersType$ FINALITY | ChangeType$ Creature.YouOwn | ChangeNum$ 1 | Hidden$ True | Mandatory$ True\nOracle:At your end step, you may sacrifice two other nonland permanents to return a creature card from your graveyard with a finality counter.";
const SEARCH: &str = "Name:Test Shale Ground\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Creature.OppCtrl | SubAbility$ Find | SpellDescription$ Text.\n\
 SVar:Find:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land.Basic | DefinedPlayer$ TargetedController | Tapped$ True | WithCountersType$ STUN\nOracle:Destroy target creature an opponent controls. Its controller searches their library for a basic land card, puts it onto the battlefield tapped with a stun counter, then shuffles.";
const LOCK: &str = "Name:Test Shale Seal\nManaCost:0\nTypes:Artifact\nS:Mode$ CantPutCounter | AffectedZone$ Battlefield | ValidCard$ Creature.inZoneBattlefield,Artifact.inZoneBattlefield | Description$ Text.\nOracle:Text.";
fn game() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, CALL, KILL, GATE, BOTH, SCHOOL, SEARCH, LOCK], &[]),
        999,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
#[test]
fn a_chosen_creature_enters_with_finality_then_exiles_instead_of_dying() {
    let mut sc = game();
    let own = sc.cards(A, Graveyard, &["Test Shale Fox"; 2]);
    sc.card(B, Graveyard, "Test Shale Fox");
    sc.cards(A, Hand, &["Test Shale Call", "Test Shale Doom"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Shale Call").pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("first fox", |_, o| *o == OptionDesc::Card { card: own[0] });
        assert_eq!(g.st.object(own[1]).zone, Graveyard);
        let fox = g.find(A, Battlefield, "Test Shale Fox").unwrap();
        assert_eq!(g.st.object(fox).counters_of(C::FINALITY), 1);
        g.cast("Test Shale Doom").target_object(fox).pass_all();
        assert!(g.find(A, Exile, "Test Shale Fox").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn a_prohibited_entry_is_never_offered_as_a_mandatory_choice() {
    let mut sc = game();
    sc.card(B, Battlefield, "Test Shale Gate");
    let own = sc.cards(A, Graveyard, &["Test Shale Fox"; 2]);
    sc.card(A, Hand, "Test Shale Call");
    let mut s = Script::new(sc.build());
    s.cast("Test Shale Call").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for id in own {
        assert_eq!(s.st.object(id).zone, Graveyard);
    }
}
#[test]
fn a_counter_prohibition_still_allows_entry_and_otherwise_both_keywords_work() {
    for stop in [false, true] {
        let mut sc = game();
        if stop {
            sc.card(B, Battlefield, "Test Shale Seal");
        }
        let old = sc.card(A, Graveyard, "Test Shale Fox");
        let spell = sc.card(A, Hand, "Test Shale Pair");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("lifelink counter") && text.contains("vigilance counter"),
            "{text}"
        );
        s.cast("Test Shale Pair").target_object(old).pass_all();
        let new = s.find(A, Battlefield, "Test Shale Fox").unwrap();
        assert_eq!(s.st.object(new).counters.len(), if stop { 0 } else { 2 });
        for k in [Keyword::Lifelink, Keyword::Vigilance] {
            assert_eq!(chars(&s.st, new).keywords.contains(&k), !stop);
        }
    }
}
#[test]
fn the_target_controller_searches_and_the_found_land_has_its_stun_counter() {
    let mut sc = game();
    let old = sc.card(B, Battlefield, "Test Shale Fox");
    sc.card(A, Hand, "Test Shale Ground");
    let mut s = Script::new(sc.build());
    s.cast("Test Shale Ground").target_object(old).pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::SearchLibrary));
    assert!(player_view(&s.st, A).decision.is_none());
    s.respond(Response::Pick(vec![1]));
    let land = s.find(B, Battlefield, "Forest").unwrap();
    assert!(s.st.object(land).tapped);
    assert_eq!(s.st.object(land).counters_of(C::STUN), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
}
#[test]
fn the_class_can_return_a_creature_just_sacrificed_for_the_effect() {
    let mut sc = game();
    sc.card(A, Battlefield, "Test Shale Lesson");
    sc.cards(A, Battlefield, &["Test Shale Fox"; 2]);
    let mut s = Script::new(sc.build());
    s.activate("Test Shale Lesson").pay().pass_all();
    for _ in 0..32 {
        if s.st.turn.step == Step::End {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
    }
    s.pass_all().pick("pay", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![0]));
    let id = s.find(A, Battlefield, "Test Shale Fox").unwrap();
    assert_eq!(s.st.object(id).counters_of(C::FINALITY), 1);
}
#[test]
fn malformed_counter_lists_and_unsupported_choices_remain_blocked() {
    for bad in [
        BOTH.replace("Lifelink,Vigilance", "Lifelink,Lifelink"),
        CALL.replace("FINALITY", "FINALITY,P1P1"),
        CALL.replace("ChangeNum$ 1", "ChangeNum$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
