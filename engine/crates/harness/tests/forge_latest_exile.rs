//! D-1202. See docs/rules-notes/d1202-latest-exile.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, events::Until, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sunset Pearl";
const RED: &str = "Test Orange Beam";
const BLUE: &str = "Test Violet Beam";

const PEARL: &str = "Name:Test Sunset Pearl\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Charge | TriggerDescription$ Text.\n\
 SVar:Charge:DB$ PutCounter | CounterType$ ENERGY | CounterNum$ 2 | Defined$ You\n\
 T:Mode$ SpellCast | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | ValidCard$ Card.!wasCastFromYourHand | Execute$ Zap | TriggerDescription$ Text.\n\
 SVar:Zap:DB$ DealDamage | Defined$ Opponent | NumDmg$ 3\n\
 A:AB$ ChangeZone | Origin$ Command | Destination$ Exile | Cost$ T PayEnergy<2> | Defined$ Imprinted | SubAbility$ Wipe | SpellDescription$ Text.\n\
 SVar:Wipe:DB$ Cleanup | ClearImprinted$ True | ClearRemembered$ True | SubAbility$ Stash\n\
 SVar:Stash:DB$ Dig | DigNum$ 1 | Defined$ You | DestinationZone$ Exile | ChangeNum$ All | RememberChanged$ True | SubAbility$ Allow\n\
 SVar:Allow:DB$ Effect | Duration$ Permanent | StaticAbilities$ Offer | RememberObjects$ Remembered | ImprintOnHost$ True | ForgetOnMoved$ Exile\n\
 SVar:Offer:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.IsRemembered | MayPlay$ True\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | ValidCard$ Card.Self | Destination$ Any | Execute$ Leave\n\
 SVar:Leave:DB$ Cleanup | ClearImprinted$ True\nOracle:Use the marked card until you exile another card with this pearl.";
const FIRST: &str = "Name:Test Orange Beam\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const SECOND: &str = "Name:Test Violet Beam\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
const WAKE: &str = "Name:Test Pearl Wind\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Artifact\nOracle:Text.";
const KILL: &str = "Name:Test Pearl Drop\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Text.";
const TAKE: &str = "Name:Test Pearl Hook\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent\nOracle:Text.";

fn scene(energy: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PEARL, FIRST, SECOND, WAKE, KILL, TAKE], &[]),
        1202,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        if energy != 0 {
            sc.st.players[p.index()].counters.insert(C::ENERGY, energy);
        }
        sc.cards(
            p,
            Hand,
            &["Test Pearl Wind", "Test Pearl Drop", "Test Pearl Hook"],
        );
    }
    sc
}
fn again(s: &mut Script) {
    s.cast("Test Pearl Wind")
        .target(NAME)
        .pay()
        .pass_all()
        .activate(NAME)
        .pay()
        .pass_all();
}

#[test]
fn cr_107_14_energy_and_a_spell_cast_from_exile() {
    let mut sc = scene(0);
    let card = sc.card(A, Hand, NAME);
    sc.card(A, Library, RED);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("until you exile another card with this artifact")
            && !text.contains("remain")
            && text.contains("{E}"),
        "{text}"
    );
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(s.st.player(A).counters_of(C::ENERGY), 2);
    s.activate(NAME).pay();
    assert_eq!(s.st.player(A).counters_of(C::ENERGY), 0);
    s.pass_all();
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::MayPlay {
                player: A,
                until: Until::NextLinkedExile,
                ..
            }
        )),
        1
    );
    s.cast(RED).pay().pass_all();
    assert_eq!(s.st.player(B).life, 37);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}

#[test]
fn cr_611_2a_only_successful_exile_ends_the_previous_grant() {
    for empty in [false, true] {
        let mut sc = scene(4);
        sc.card(A, Battlefield, NAME);
        if !empty {
            sc.card(A, Library, BLUE);
        }
        sc.card(A, Library, RED);
        let mut s = Script::new(sc.build());
        s.activate(NAME).pay().pass_all();
        assert!(s.can_cast(RED));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            again(g);
            assert_eq!(g.can_cast(RED), empty);
            assert_eq!(g.can_cast(BLUE), !empty);
            if !empty {
                g.cast(BLUE).pay().pass_all().pass_all();
                assert!(!g.can_cast(RED));
                assert!(g.find(A, Exile, RED).is_some());
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_113_7a_leaving_the_battlefield_does_not_end_the_permission() {
    for before in [true, false] {
        let mut sc = scene(2);
        sc.card(A, Battlefield, NAME);
        sc.card(A, Library, "Forest");
        let mut s = Script::new(sc.build());
        s.activate(NAME).pay();
        if !before {
            s.pass_all();
        }
        s.cast("Test Pearl Drop").target(NAME).pay().pass_all();
        if before {
            s.pass_all();
        }
        assert!(s.st.stack.is_empty());
        let id = s.find(A, Exile, "Forest").unwrap();
        s.pick(
            "play exiled land",
            |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==id),
        );
        assert_eq!(s.st.player(A).lands_played_this_turn, 1);
        assert_eq!(s.st.player(B).life, 40);
    }
}

#[test]
fn cr_109_5_another_controller_exiles_their_own_card_independently() {
    let mut sc = scene(2);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Library, RED);
    sc.card(B, Library, BLUE);
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .pay()
        .pass_all()
        .pass()
        .cast("Test Pearl Hook")
        .target(NAME)
        .pay()
        .pass_all();
    s.pass()
        .cast("Test Pearl Wind")
        .target(NAME)
        .pay()
        .pass_all();
    s.pass().activate(NAME).pay().pass_all();
    assert!(s.can_cast(RED) && !s.can_cast(BLUE));
    s.pass();
    assert!(!s.can_cast(RED) && s.can_cast(BLUE));
}

#[test]
fn cr_400_7_two_sources_create_separate_permissions() {
    let mut sc = scene(4);
    sc.cards(A, Battlefield, &[NAME, NAME]);
    sc.cards(A, Library, &[RED, BLUE]);
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.activate(NAME).pay().pass_all();
    }
    assert!(s.can_cast(RED) && s.can_cast(BLUE));
}

#[test]
fn reject_incomplete_bookkeeping_or_other_durations() {
    for bad in [
        PEARL.replace("ImprintOnHost$ True", "ImprintOnHost$ False"),
        PEARL.replace("until you exile another", "until you cast another"),
        PEARL.replace("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        PEARL.replace("ClearImprinted$ True", "ClearImprinted$ False"),
        PEARL.replace(
            "DB$ Cleanup | ClearImprinted$ True\nOracle",
            "DB$ Cleanup | ClearImprinted$ True | Optional$ True\nOracle",
        ),
        PEARL.replace("DigNum$ 1", "DigNum$ 2"),
        PEARL.replace("Card.IsRemembered", "Card"),
        PEARL.replace("Execute$ Leave", "Execute$ Missing"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
