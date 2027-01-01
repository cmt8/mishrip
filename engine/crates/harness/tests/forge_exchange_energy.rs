//! D-816. CR 107.14, 118.12, 608.2b, 701.12 and 702.11.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KITE: &str = "Name:Test Kite\nManaCost:0\nTypes:Creature Bird\nPT:1/3\n\
 K:Hexproof:Activated:activated abilities\nK:Hexproof:Triggered:triggered abilities\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Deal | TriggerDescription$ Text.\n\
 SVar:Deal:DB$ ExchangeControl | Defined$ Self | ValidTgts$ Creature.OppCtrl | RememberExchanged$ True | SubAbility$ Charge\n\
 SVar:Charge:DB$ PutCounter | ConditionDefined$ Remembered | ConditionPresent$ Card | Defined$ You | CounterType$ ENERGY | CounterNum$ 2 | SubAbility$ Offer\n\
 SVar:Offer:DB$ SacrificeAll | ConditionDefined$ Remembered | ConditionPresent$ Card | Defined$ Targeted | UnlessCost$ PayEnergy<Price> | UnlessPayer$ You | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\nSVar:Price:Targeted$CardManaCost\nOracle:Text.";
const BEAR: &str = "Name:Test Cub\nManaCost:3\nTypes:Creature Bear\nPT:2/2\nOracle:";
const COIL: &str = "Name:Test Coil\nManaCost:1\nTypes:Artifact\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ You | ValidCounterType$ ENERGY | ReplaceWith$ Double | Description$ Text.\n\
 SVar:Double:DB$ ReplaceCounter | ValidCounterType$ ENERGY | ChooseCounter$ True | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
const STEAL: &str = "Name:Test Seize\nManaCost:0\nTypes:Instant\n\
 A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const NET: &str = "Name:Test Net\nManaCost:0\nTypes:Artifact\n\
 A:AB$ Tap | Cost$ T | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MESH: &str = "Name:Test Mesh\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Catch | TriggerDescription$ Text.\n\
 SVar:Catch:DB$ Tap | ValidTgts$ Creature\nOracle:Text.";

fn scene(bear: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[KITE, bear, COIL, STEAL, NET, MESH], &[]),
        816,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc
}

#[test]
fn cr_118_12_pay_after_replacement_or_sacrifice_without_undoing_the_exchange() {
    for (double, pay) in [(true, true), (true, false), (false, false)] {
        let mut sc = scene(BEAR);
        sc.card(A, Hand, "Test Kite");
        let bear = sc.card(B, Battlefield, "Test Cub");
        if double {
            sc.card(A, Battlefield, "Test Coil");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Kite")
            .pass_all()
            .target_object(bear)
            .pass_all();
        let kite = s.find(A, Battlefield, "Test Kite").unwrap();
        let text = rules_text(s.st.card_def(kite)).join(" ").to_lowercase();
        assert!(
            text.contains("hexproof from activated and triggered abilities")
                && text.contains("you get {e}{e},")
                && text.contains("equal to its mana value"),
            "{text}"
        );
        assert_eq!(chars(&s.st, kite).controller, B);
        if double {
            assert_eq!(chars(&s.st, bear).controller, A);
            assert_eq!(s.who(), A);
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 4);
            assert!(s.has(|_, o| matches!(o,OptionDesc::PayCost{cost} if cost.energy==3)));
            s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.pick("decide", |_, o| {
                matches!(o, OptionDesc::PayCost { .. }) == pay
            })
            .pay();
        }
        assert_eq!(
            s.st.player(A).counters_of(CounterKind::ENERGY),
            if pay {
                1
            } else if double {
                4
            } else {
                2
            }
        );
        assert_eq!(s.st.player(B).counters_of(CounterKind::ENERGY), 0);
        assert_eq!(
            s.count(|e| matches!(e, Event::Sacrificed { player: A, .. })),
            usize::from(!pay)
        );
        assert_eq!(s.find(B, Graveyard, "Test Cub").is_some(), !pay);
        if pay {
            assert_eq!(chars(&s.st, bear).controller, A);
        }
    }
}

#[test]
fn cr_107_14_a_zero_price_still_allows_declining() {
    for pay in [true, false] {
        let mut sc = scene(&BEAR.replace("ManaCost:3", "ManaCost:0"));
        sc.card(A, Hand, "Test Kite");
        let bear = sc.card(B, Battlefield, "Test Cub");
        let mut s = Script::new(sc.build());
        s.cast("Test Kite")
            .pass_all()
            .target_object(bear)
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        s.pick("decide", |_, o| matches!(o, OptionDesc::Accept) == pay)
            .pay();
        assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 2);
        assert_eq!(s.find(B, Graveyard, "Test Cub").is_some(), !pay);
    }
}

#[test]
fn cr_701_12b_no_exchange_means_no_counters_or_payment() {
    let mut sc = scene(BEAR);
    sc.card(A, Hand, "Test Kite");
    sc.card(B, Hand, "Test Seize");
    let bear = sc.card(B, Battlefield, "Test Cub");
    let mut s = Script::new(sc.build());
    s.cast("Test Kite").pass_all().target_object(bear);
    let kite = s.find(A, Battlefield, "Test Kite").unwrap();
    s.pass()
        .cast("Test Seize")
        .target_object(kite)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, kite).controller, B);
    assert_eq!(chars(&s.st, bear).controller, B);
    assert_eq!(s.st.player(A).counters_of(CounterKind::ENERGY), 0);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Sacrificed { .. } | Event::UnlessPaid { .. } | Event::Fizzled { .. }
        )),
        0
    );
}

#[test]
fn cr_702_11_only_opposing_abilities_are_barred() {
    for own in [true, false] {
        let mut sc = scene(BEAR);
        let kite = sc.card(if own { A } else { B }, Battlefield, "Test Kite");
        let net = sc.card(A, Battlefield, "Test Net");
        sc.cards(A, Hand, &["Test Mesh", "Test Seize"]);
        let mut s = Script::new(sc.build());
        assert!(chars(&s.st, kite).has(Keyword::Hexproof));
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==net)),
            own
        );
        s.cast("Test Mesh").pass_all();
        if own {
            s.target_object(kite).pass_all();
        }
        assert_eq!(s.st.object(kite).tapped, own);
        s.cast("Test Seize").target_object(kite).pay().pass_all();
        assert_eq!(chars(&s.st, kite).controller, A);
    }
}

#[test]
fn cr_608_2b_recheck_the_ability_after_control_changes() {
    let mut sc = scene(BEAR);
    let kite = sc.card(A, Battlefield, "Test Kite");
    sc.card(A, Battlefield, "Test Net");
    sc.card(B, Hand, "Test Seize");
    let mut s = Script::new(sc.build());
    s.activate("Test Net")
        .target_object(kite)
        .pass()
        .cast("Test Seize")
        .target_object(kite)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert!(!s.st.object(kite).tapped);
}

#[test]
fn unpaired_hexproof_or_modified_exchange_chains_block() {
    for bad in [
        KITE.replace("K:Hexproof:Activated:activated abilities\n", ""),
        KITE.replace("K:Hexproof:Triggered:triggered abilities\n", ""),
        KITE.replace("CounterNum$ 2", "CounterNum$ 0"),
        KITE.replace("ConditionDefined$ Remembered", "ConditionDefined$ Self"),
        KITE.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        KITE.replace("Targeted$CardManaCost", "Targeted$CardPower"),
        KITE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
