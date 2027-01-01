//! CR 118.12. Pay the difference during resolution, before shuffling.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Workshop Trade";
const TRADE:&str="Name:Test Workshop Trade
ManaCost:0
Types:Sorcery
A:SP$ Sacrifice | SacValid$ Artifact | RememberSacrificed$ True | SubAbility$ Start | SpellDescription$ Text.
SVar:Start:DB$ StoreSVar | Type$ Number | SVar$ Credit | Expression$ -1 | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0 | SubAbility$ Measure
SVar:Measure:DB$ StoreSVar | Type$ Calculate | SVar$ Credit | Expression$ Worth | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | SubAbility$ Reset
SVar:Reset:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Shop
SVar:Shop:DB$ ChangeZone | Origin$ Library | Destination$ Library | ChangeType$ Artifact | ChangeNum$ 1 | RememberChanged$ True | ConditionCheckSVar$ Credit | ConditionSVarCompare$ GE0 | SubAbility$ Free
SVar:Free:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | NoLooking$ True | Mandatory$ True | Defined$ Remembered | ChangeNum$ 1 | ConditionCheckSVar$ Credit | ConditionSVarCompare$ GEWorth | SubAbility$ Buy
SVar:Buy:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | NoLooking$ True | Mandatory$ True | Defined$ Remembered | ChangeNum$ 1 | ConditionCheckSVar$ Credit | ConditionSVarCompare$ LTWorth | UnlessCost$ Fee | UnlessPayer$ You | UnlessSwitched$ True | UnlessResolveSubs$ WhenNotPaid | SubAbility$ Reject | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1
SVar:Reject:DB$ ChangeZone | Origin$ Library | Destination$ Graveyard | NoLooking$ True | Mandatory$ True | Defined$ Remembered | ChangeNum$ 1 | ConditionCheckSVar$ Credit | ConditionSVarCompare$ LTWorth | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1
SVar:Credit:Number$0
SVar:Worth:RememberedLKI$CardManaCost
SVar:Fee:SVar$Worth/Minus.Credit
Oracle:Text.";
const RING: &str = "Name:Test Copper Loop\nManaCost:2\nTypes:Artifact\nOracle:Text.";
const LAMP: &str = "Name:Test Shade Lamp\nManaCost:4\nTypes:Artifact\nOracle:Text.";
const SHARD: &str = "Name:Test Small Shard\nManaCost:1\nTypes:Artifact\nOracle:Text.";
const LOCK: &str = "Name:Test Closed Shelf\nManaCost:3\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Opponent | AddKeyword$ Spells and abilities you control can't cause you to search your library. | Description$ Text.\nOracle:Text.";
const VOID:&str="Name:Test Scrap Chute\nManaCost:0\nTypes:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.
SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TRADE, RING, LAMP, SHARD, LOCK, VOID], &[]),
        1320,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(
        A,
        Library,
        &[
            "Test Copper Loop",
            "Forest",
            "Test Small Shard",
            "Test Shade Lamp",
        ],
    );
    sc
}
fn choose(s: &mut Script, name: &str) {
    s.pick(
        "card",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}
fn begin(mana: usize) -> Script {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Copper Loop");
    sc.cards(A, Battlefield, &vec!["Forest"; mana]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    choose(&mut s, "Test Copper Loop");
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.options().len(), 3);
    assert!(player_view(&s.st, B).decision.is_none());
    s
}
#[test]
fn pay_exactly_the_difference_or_decline_before_the_shuffle() {
    for pay in [true, false] {
        let mut s = begin(2);
        choose(&mut s, "Test Shade Lamp");
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        assert!(s.has(|_,o|matches!(o,OptionDesc::PayCost{cost} if cost.mana.as_ref().unwrap().mana_value()==2)));
        assert!(player_view(&s.st, B).revealed.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pick("price", |_, o| {
                if pay {
                    matches!(o, OptionDesc::PayCost { .. })
                } else {
                    *o == OptionDesc::Decline
                }
            })
            .pay();
            let dest = if pay { Battlefield } else { Graveyard };
            assert!(g.find(A, dest, "Test Shade Lamp").is_some());
            let moved = g
                .events
                .iter()
                .position(|e| matches!(e,Event::ZoneChange{from:Library,to,..} if *to==dest))
                .unwrap();
            let shuffle = g
                .events
                .iter()
                .position(|e| matches!(e, Event::Shuffled { player: A }))
                .unwrap();
            assert!(moved < shuffle);
        }
        assert_eq!(save_json(&s.st), save_json(&copy.st));
    }
}
#[test]
fn no_payment_when_free_or_unaffordable_and_a_failed_find_still_shuffles() {
    for (card, dest) in [
        ("Test Copper Loop", Battlefield),
        ("Test Small Shard", Battlefield),
        ("Test Shade Lamp", Graveyard),
    ] {
        let mut s = begin(1);
        choose(&mut s, card);
        assert!(s.find(A, dest, card).is_some());
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
    let mut s = begin(2);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert_eq!(s.st.zones.list(Library, A).len(), 4);
}
#[test]
fn no_sacrifice_means_no_search_while_an_independent_prohibition_keeps_the_shuffle() {
    for (pay, banned) in [(false, false), (false, true), (true, true)] {
        let mut sc = scene();
        if banned {
            sc.card(B, Battlefield, "Test Closed Shelf");
        }
        if pay {
            sc.card(A, Battlefield, "Test Copper Loop");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        if pay {
            choose(&mut s, "Test Copper Loop");
        }
        assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 0);
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { player: A })),
            usize::from(pay)
        );
        assert_eq!(s.st.zones.list(Library, A).len(), 4);
    }
}
#[test]
fn a_redirected_sacrifice_still_counts_at_its_battlefield_value() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Scrap Chute");
    sc.card(A, Battlefield, "Test Copper Loop");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    choose(&mut s, "Test Copper Loop");
    assert!(s.find(A, Exile, "Test Copper Loop").is_some());
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    choose(&mut s, "Test Copper Loop");
    assert!(s.find(A, Battlefield, "Test Copper Loop").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
}
#[test]
fn mismatched_memory_payment_or_graveyard_branch_stays_blocked() {
    for bad in [
        "UnlessPayer$ You",
        "Expression$ -1",
        "SVar$Worth/Minus.Credit",
        "ConditionSVarCompare$ GEWorth",
        "Destination$ Graveyard",
    ] {
        assert!(!forge_test_blockers(&TRADE.replace(bad, "Invalid$ True")).is_empty());
    }
}
