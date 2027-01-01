//! D-1626. Counter placements by player and controller, counted at the event.
use card_model::{CounterHistory::*, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LEDGER: &str = "Name:Test Field Ledger\nManaCost:0\nTypes:Artifact\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Hatch | TriggerDescription$ Text.\n\
SVar:Hatch:DB$ Token | TokenAmount$ X | TokenOwner$ You | TokenScript$ test_crow\n\
SVar:X:Count$CountersAddedThisTurn P1P1 You Creature.YouCtrl\nOracle:Text.";
const CROW: &str = "Name:Test Field Crow\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nOracle:";
const HOUND: &str = "Name:Test Field Hound\nManaCost:0\nTypes:Creature Dog\nPT:2/2\n\
S:Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Trample | CheckSVar$ X | Description$ Text.\n\
SVar:X:Count$CountersAddedThisTurn P1P1 You Creature\nOracle:Text.";
const BELL: &str = "Name:Test Field Bell\nManaCost:1\nTypes:Artifact\n\
T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | CheckSVar$ X | Execute$ Light | TriggerDescription$ Text.\n\
SVar:Light:DB$ GainLife | LifeAmount$ 1\n\
SVar:X:Count$CountersAddedThisTurn P1P1 Player Permanent.YouCtrl\nOracle:Text.";
const POST: &str = "Name:Test Field Post\nManaCost:1\nTypes:Artifact\n\
T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | CheckSVar$ X | Execute$ Light | TriggerDescription$ Text.\n\
SVar:Light:DB$ GainLife | LifeAmount$ 2\nSVar:X:Count$CountersAddedThisTurn Any You Creature\nOracle:Text.";
const EWE: &str = "Name:Test Field Ewe\nManaCost:0\nTypes:Creature Sheep\nPT:1/1\nK:etbCounter:P1P1:2\nOracle:Text.";
const PUT: &str = "Name:Test Bright Grass\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ P1P1 | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STUN: &str = "Name:Test Deep Sleep\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ STUN | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FALL: &str = "Name:Test Field Fade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SEASON: &str = "Name:Test Double Growth\nManaCost:1\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Repl | Description$ Text.\n\
SVar:Repl:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[LEDGER, HOUND, BELL, POST, EWE, PUT, STUN, FALL, SEASON],
            &[("test_crow", CROW)],
        ),
        1626,
    );
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}

#[test]
fn doubled_entry_placements_count_after_the_creature_has_left() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Double Growth");
    sc.cards(
        A,
        Hand,
        &["Test Field Ewe", "Test Field Fade", "Test Field Ledger"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Field Ewe").pay().pass_all();
    let ewe = s.find(A, Battlefield, "Test Field Ewe").unwrap();
    assert_eq!(s.st.object(ewe).counters_of(CounterKind::PlusOne), 4);
    s.cast("Test Field Fade")
        .target_object(ewe)
        .pay()
        .pass_all();
    s.cast("Test Field Ledger").pay().pass_all();
    let ledger = s.find(A, Battlefield, "Test Field Ledger").unwrap();
    let text = rules_text(s.st.card_def(ledger)).join(" ");
    assert!(
        text.contains("+1/+1 counters you've put on creatures"),
        "{text}"
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.pass_all();
        assert_eq!(game.st.turn.step, Step::End);
        game.pass_all();
        assert_eq!(
            game.st
                .zones
                .battlefield
                .iter()
                .filter(|&&id| game.name(id) == "Test Field Crow")
                .count(),
            4
        );
        game.pass_all();
        assert!(game.st.player(A).counter_totals_this_turn.is_empty());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn the_placer_and_the_receiving_creatures_controller_can_differ() {
    let mut sc = setup();
    let dog = sc.card(A, Battlefield, "Test Field Hound");
    let theirs = sc.card(B, Battlefield, "Test Field Hound");
    sc.card(A, Hand, "Test Bright Grass");
    let mut s = Script::new(sc.build());
    assert!(!chars(&s.st, dog).has(Keyword::Trample));
    s.cast("Test Bright Grass")
        .target_object(theirs)
        .pay()
        .pass_all();
    assert!(chars(&s.st, dog).has(Keyword::Trample));
    assert!(!chars(&s.st, theirs).has(Keyword::Trample));
    let view = player_view(&s.st, B);
    let totals = &view.players[A.index()].counter_totals_this_turn;
    assert_eq!(totals[&PlusOnCreatures], 2);
    assert!(!totals.contains_key(&PlusOnYourCreatures));
    assert_eq!(
        view.players[B.index()].counter_totals_this_turn[&PlusOnYourPermanents],
        2
    );
    s.pass_all().pass_all();
    assert!(!chars(&s.st, dog).has(Keyword::Trample));
}

#[test]
fn a_noncreature_and_a_different_counter_kind_satisfy_different_conditions() {
    for stun in [false, true] {
        let mut sc = setup();
        let dog = sc.card(A, Battlefield, "Test Field Hound");
        let bell = sc.card(A, Battlefield, "Test Field Bell");
        sc.card(A, Battlefield, "Test Field Post");
        let spell = if stun {
            "Test Deep Sleep"
        } else {
            "Test Bright Grass"
        };
        sc.card(A, Hand, spell);
        let mut s = Script::new(sc.build());
        s.cast(spell)
            .target_object(if stun { dog } else { bell })
            .pay()
            .pass_all();
        assert!(!chars(&s.st, dog).has(Keyword::Trample));
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, if stun { 42 } else { 41 });
    }
}

#[test]
fn reject_other_placers_kinds_and_recipient_groups() {
    for bad in [
        POST.replace("Any You", "Any Opponent"),
        HOUND.replace("P1P1", "M1M1"),
        BELL.replace("Permanent.YouCtrl", "Permanent.OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
