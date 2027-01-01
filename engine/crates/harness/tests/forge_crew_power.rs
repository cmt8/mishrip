//! D-559. See docs/rules-notes/d559-crew-power.md.
use card_model::{CardType, CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WAGON: &str = "Test Sky Wagon";
const TOKEN:&str="Name:Test Trial Pilot
ManaCost:no cost
Types:Creature Pilot
PT:1/1
S:Mode$ TapPowerValue | ValidSA$ Activated.Crew+Vehicle | ValidCard$ Card.Self | Value$ 2 | Description$ Text.
Oracle:Text.";
const RECRUIT: &str = "Name:Test Training Day
ManaCost:0
Types:Sorcery
A:SP$ Token | TokenScript$ test_trial | SpellDescription$ Text.
Oracle:Text.";
const OX:&str="Name:Test Sky Ox
ManaCost:1
Types:Creature Ox
PT:0/4
S:Mode$ TapPowerValue | ValidSA$ Activated.Crew+Vehicle | ValidCard$ Card.Self | Value$ Toughness | Description$ Text.
Oracle:Text.";
const QUIET: &str = "Name:Test Lost License
ManaCost:0
Types:Instant
A:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.
Oracle:Text.";
fn setup(n: u8) -> Scenario {
    let vehicle = format!(
        "Name:Test Sky Wagon\nManaCost:2\nTypes:Artifact Vehicle\nPT:6/6\nK:Crew:{n}\nOracle:Crew {n}"
    );
    let db = forge_test_catalog(&[&vehicle, RECRUIT, OX, QUIET], &[("test_trial", TOKEN)]);
    let mut sc = Scenario::new(GameConfig::commander(2), db, 559);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, WAGON);
    sc.cards(A, Hand, &["Test Training Day", "Test Lost License"]);
    sc
}
fn can_crew(s: &Script) -> bool {
    s.has(|s, o| matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)==WAGON))
}
#[test]
fn a_fresh_pilot_crews_for_three_but_has_one_power() {
    let mut sc = setup(3);
    let ox = sc.card(A, Battlefield, "Test Sky Ox");
    let mut s = Script::new(sc.build());
    s.cast("Test Training Day").pay().pass_all();
    let pilot = s.find(A, Battlefield, "Test Trial Pilot").unwrap();
    let cart = s.find(A, Battlefield, WAGON).unwrap();
    let text = rules_text(s.st.card_def(pilot)).join(" ");
    assert!(
        text.contains("as though its power were 2 greater"),
        "{text}"
    );
    s.activate(WAGON);
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    s.pick("pilot", |_, o| *o == OptionDesc::Card { card: pilot });
    assert_eq!(
        s.options(),
        [OptionDesc::Decline, OptionDesc::Card { card: ox }]
    );
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pick("stop", |_, o| *o == OptionDesc::Decline).pass_all();
    assert!(!s.st.object(ox).tapped);
    assert!(s.st.object(pilot).tapped);
    assert!(chars(&s.st, cart).is(CardType::Creature));
    assert_eq!(chars(&s.st, pilot).power, Some(1));
}
#[test]
fn a_lost_ability_no_longer_makes_the_activation_payable() {
    let mut s = Script::new(setup(3).build());
    assert!(!can_crew(&s));
    s.cast("Test Training Day").pay().pass_all();
    assert!(can_crew(&s));
    s.cast("Test Lost License")
        .target("Test Trial Pilot")
        .pay()
        .pass_all();
    assert!(!can_crew(&s));
}
#[test]
fn current_toughness_includes_counters_but_does_not_change_power() {
    for bonus in [0, 1] {
        let mut sc = setup(5);
        let ox = sc.card(A, Battlefield, "Test Sky Ox");
        if bonus != 0 {
            sc.counters(ox, PlusOne, bonus);
        }
        let mut s = Script::new(sc.build());
        assert_eq!(can_crew(&s), bonus == 1);
        if bonus != 0 {
            s.activate(WAGON)
                .pick("ox", |_, o| *o == OptionDesc::Card { card: ox })
                .pass_all();
            assert!(s.st.object(ox).tapped);
            assert_eq!(chars(&s.st, ox).power, Some(1));
        }
    }
}
#[test]
fn reject_other_costs_other_subjects_and_unknown_values() {
    for bad in [
        OX.replace(
            "Activated.Crew+Vehicle",
            "Activated.Crew+Vehicle,Activated.Saddle+Creature",
        ),
        OX.replace("Activated.Crew+Vehicle", "Activated.Station"),
        OX.replace("Card.Self", "Creature.YouCtrl"),
        OX.replace("Toughness", "X"),
        OX.replace("Toughness", "0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1355. Only the combined contribution modifies both costs.
const PILOT: &str = "Name:Test Trail Pilot\nManaCost:no cost\nTypes:Creature Pilot\nPT:1/1\n\
S:Mode$ TapPowerValue | ValidSA$ Activated.Saddle+Mount,Activated.Crew+Vehicle | ValidCard$ Card.Self | Value$ 2 | Description$ Text.\nOracle:Text.";
const RIDE: &str = "Name:Test Trail Elk\nManaCost:1\nTypes:Creature Elk Mount\nPT:4/4\nK:Saddle:3\n\
T:Mode$ Attacks | ValidCard$ Card.Self+IsSaddled | TriggerZones$ Battlefield | Execute$ Sing | TriggerDescription$ Text.\n\
SVar:Sing:DB$ GainLife | LifeAmount$ 4\nOracle:Text.";
const CAR: &str =
    "Name:Test Trail Car\nManaCost:2\nTypes:Artifact Vehicle\nPT:6/5\nK:Crew:3\nOracle:Crew 3";
const COPY: &str = "Name:Test Trail Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BLINK: &str = "Name:Test Trail Mist\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | RememberChanged$ True | SubAbility$ Home | SpellDescription$ Text.\n\
 SVar:Home:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const ELK: &str = "Test Trail Elk";
fn trail(ride: &str, pilot: &str) -> (Scenario, engine_core::ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[ride, CAR, COPY, BLINK, RECRUIT, QUIET],
            &[("test_trial", pilot)],
        ),
        1355,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    let elk = sc.card(A, Battlefield, ELK);
    sc.cards(
        A,
        Hand,
        &[
            "Test Training Day",
            "Test Training Day",
            "Test Lost License",
            "Test Trail Echo",
            "Test Trail Mist",
        ],
    );
    (sc, elk)
}
fn offered(s: &Script, name: &str) -> bool {
    s.has(|s, o| matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)==name))
}
fn recruit(s: &mut Script) -> engine_core::ObjectId {
    s.cast("Test Training Day").pay().pass_all();
    *s.st
        .zones
        .battlefield
        .iter()
        .rev()
        .find(|id| s.st.object(**id).is_token)
        .unwrap()
}
#[test]
fn cr_702_171_a_new_pilot_can_pay_both_abilities_only_on_the_correct_subtype() {
    for (ride, pilot, saddle) in [
        (RIDE.to_owned(), PILOT, true),
        (RIDE.to_owned(), TOKEN, false),
        (RIDE.replace("Elk Mount", "Elk"), PILOT, false),
    ] {
        let (mut sc, elk) = trail(&ride, pilot);
        sc.card(A, Battlefield, "Test Trail Car");
        sc.card(B, Battlefield, ELK);
        let mut s = Script::new(sc.build());
        assert!(!offered(&s, ELK));
        let id = recruit(&mut s);
        assert_eq!(offered(&s, ELK), saddle);
        assert!(offered(&s, "Test Trail Car"));
        if pilot == PILOT {
            assert!(
                rules_text(s.st.card_def(id))
                    .join(" ")
                    .contains("saddles Mounts and crews Vehicles")
            );
        }
        s.activate("Test Trail Car")
            .pick("pilot", |_, o| *o == OptionDesc::Card { card: id });
        assert!(s.options().contains(&OptionDesc::Decline));
        s.pick("stop", |_, o| *o == OptionDesc::Decline).pass_all();
        assert!(s.st.object(id).tapped && !s.st.object(elk).tapped);
        assert_eq!(chars(&s.st, id).power, Some(1));
    }
}
#[test]
fn the_designation_starts_on_resolution_and_is_checked_as_the_mount_attacks() {
    for saddle in [false, true] {
        let (sc, elk) = trail(RIDE, PILOT);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(elk)).join(" ");
        assert!(
            text.contains("Saddle 3")
                && text.contains("attacks while saddled")
                && text.contains("only as a sorcery"),
            "{text}"
        );
        let id = recruit(&mut s);
        if saddle {
            s.activate(ELK)
                .pick("pilot", |_, o| *o == OptionDesc::Card { card: id });
            assert!(s.st.object(id).tapped && !s.st.object(elk).saddled);
            s.pass_all();
            assert!(
                engine_core::player_view(&s.st, B)
                    .battlefield
                    .iter()
                    .any(|o| o.id == elk && o.saddled)
            );
            s.st = load_json(&save_json(&s.st)).unwrap();
        }
        s.pass_all();
        assert!(!offered(&s, ELK));
        s.pass_all().pick("elk", |_, o| {
            *o == OptionDesc::Attack {
                attacker: elk,
                defender: B,
            }
        });
        assert_eq!(s.st.stack.len(), usize::from(saddle));
        if saddle {
            s.pass_all();
            assert_eq!(s.st.player(A).life, 44);
        }
        for _ in 0..24 {
            if s.st.turn.active == B {
                break;
            }
            s.pass_all();
        }
        assert_eq!(s.st.turn.active, B);
        assert!(!s.st.object(elk).saddled);
    }
}
#[test]
fn repeat_saddle_is_legal_and_ability_loss_does_not_clear_the_designation() {
    let (sc, elk) = trail(RIDE, PILOT);
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        let id = recruit(&mut s);
        s.activate(ELK)
            .pick("pay", |_, o| *o == OptionDesc::Card { card: id })
            .pass_all();
        assert!(s.st.object(elk).saddled);
    }
    assert_eq!(
        s.count(|e| matches!(e, engine_core::Event::BecameSaddled { .. })),
        1
    );
    s.cast("Test Trail Echo").target_object(elk).pass_all();
    let copy = *s.st.zones.battlefield.last().unwrap();
    assert_ne!(copy, elk);
    assert!(!s.st.object(copy).saddled);
    s.cast("Test Lost License").target_object(elk).pass_all();
    assert!(s.st.object(elk).saddled);
}
#[test]
fn a_new_object_is_unsaddled_before_or_after_resolution() {
    for before in [false, true] {
        let (sc, elk) = trail(RIDE, PILOT);
        let mut s = Script::new(sc.build());
        let id = recruit(&mut s);
        s.activate(ELK)
            .pick("pay", |_, o| *o == OptionDesc::Card { card: id });
        if !before {
            s.pass_all();
        }
        s.cast("Test Trail Mist").target_object(elk).pass_all();
        if before {
            s.pass_all();
        }
        let new = s.find(A, Battlefield, ELK).unwrap();
        assert_ne!(elk, new);
        assert!(!s.st.object(new).saddled);
    }
}
#[test]
fn no_unrelated_power_contribution_or_unsupported_saddle_filter() {
    for bad in [
        PILOT.replace("Saddle+Mount", "Saddle+Creature"),
        RIDE.replace("Saddle:3", "Saddle:X"),
        RIDE.replace("Card.Self+IsSaddled", "Card.Self+SaddledThisTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2213. The same printed creature can enable both costs in one turn.
#[test]
fn layered_toughness_and_a_single_untap_cover_both_crew_and_saddle() {
    let pilot=OX.replace("Activated.Crew+Vehicle","Activated.Crew+Vehicle,Activated.Saddle+Mount")
        .replace("Oracle:Text.","T:Mode$ Taps | ValidCard$ Card.Self | TriggerZones$ Battlefield | ActivationLimit$ 1 | PlayerTurn$ True | Execute$ Ready\nSVar:Ready:DB$ Untap | Defined$ Self\nOracle:Text.");
    for both in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[if both { &pilot } else { OX }, CAR, RIDE], &[]),
            2213,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 10);
        }
        sc.turn(A, Step::PrecombatMain);
        let ox = sc.card(A, Battlefield, "Test Sky Ox");
        let elk = sc.card(A, Battlefield, ELK);
        let car = sc.card(A, Battlefield, "Test Trail Car");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, ELK), both);
        if both {
            s.activate(ELK)
                .pick("ox", |_, o| *o == OptionDesc::Card { card: ox });
            assert!(s.st.object(ox).tapped);
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all().pass_all();
            assert!(!s.st.object(ox).tapped && s.st.object(elk).saddled);
        }
        s.activate("Test Trail Car")
            .pick("ox", |_, o| *o == OptionDesc::Card { card: ox });
        if s.kind() == ChoiceKind::TapForCost {
            s.pick("stop", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(s.st.object(ox).tapped);
        assert_eq!(chars(&s.st, ox).power, Some(0));
        assert!(chars(&s.st, car).is(CardType::Creature));
    }
}
