//! D-1226. See docs/rules-notes/d1226-dealer-hand.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    layers::controller_of,
    step,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Glass Ferret";
const FERRET: &str = "Name:Test Glass Ferret\nManaCost:3 U\nTypes:Creature Ferret\nPT:4/2\n\
T:Mode$ DamageDone | ValidTarget$ Card.Self | Execute$ Sample | TriggerDescription$ Text.\n\
SVar:Sample:DB$ ChangeZone | DefinedPlayer$ TriggeredSourceController | Origin$ Hand | Destination$ Exile | ChangeType$ Card | Hidden$ True | Mandatory$ True | AtRandom$ True | RememberChanged$ True | SubAbility$ Land\n\
SVar:Land:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Hidden$ True | ChangeType$ Land.IsRemembered | GainControl$ True | Optional$ True | SubAbility$ Cast\n\
SVar:Cast:DB$ Play | ValidSA$ Spell | Valid$ Card.IsRemembered | ValidZone$ Exile | WithoutManaCost$ True | Controller$ You | Optional$ True | SubAbility$ Clean\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nOracle:Upon damage, exile a card at random from its source controller's hand. You may put a land onto the battlefield under your control. Otherwise, you may cast it without paying its mana cost.";
const ZAP: &str = "Name:Test Flashbolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DEALER: &str = "Name:Test Spark Rat\nManaCost:2\nTypes:Creature Rat\nPT:1/1\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Promise\nManaCost:6 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const FEE: &str = "Name:Test High Bid\nManaCost:4\nTypes:Sorcery\nA:SP$ GainLife | Cost$ 4 Discard<1/Card> | LifeAmount$ 6 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Switch\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FERRET, ZAP, DEALER, GAIN, FEE, TAKE], &[]),
        1226,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(B, Battlefield, NAME);
    sc
}

#[test]
fn a_lethal_spell_identifies_its_controller_then_one_foreign_sorcery_can_be_cast() {
    for take in [false, true] {
        let mut sc = setup();
        sc.cards(A, Hand, &["Test Flashbolt", "Test Promise"]);
        sc.card(C, Hand, "Forest");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(B, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("that source's controller")
                && text.contains("at random")
                && text.contains("under your control")
                && text.contains("without paying"),
            "{text}"
        );
        s.cast("Test Flashbolt").target(NAME).pay().pass_all();
        assert!(s.find(B, Graveyard, NAME).is_some());
        assert!(s.find(A, Graveyard, "Test Flashbolt").is_some());
        s.pass_all();
        assert_eq!(s.who(), B);
        assert!(
            matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }),
            "{:?}",
            s.decision()
        );
        let card = s.find(A, Exile, "Test Promise").unwrap();
        let hash = s.st.state_hash();
        assert!(step(&mut s.st, Response::Pick(vec![99])).is_err());
        assert_eq!(s.st.state_hash(), hash);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            if take {
                g.pick("cast", |_, o| *o == OptionDesc::Card { card });
                assert_eq!(g.st.stack[0].controller, B);
                g.pass_all();
                assert_eq!(g.st.player(B).life, 44);
                assert!(g.find(A, Graveyard, "Test Promise").is_some());
            } else {
                g.respond(Response::Pick(vec![]));
                assert!(g.find(A, Exile, "Test Promise").is_some());
                assert!(g.st.stack.is_empty());
            }
            assert!(g.find(C, Hand, "Forest").is_some());
        }
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn put_a_land_on_another_turn_using_the_current_dealers_hand_or_leave_it_in_exile() {
    for accept in [false, true] {
        let mut sc = setup();
        sc.card(A, Battlefield, "Test Spark Rat");
        sc.card(A, Hand, "Test Promise");
        sc.cards(C, Hand, &["Test Switch", "Island"]);
        let mut s = Script::new(sc.build());
        s.activate("Test Spark Rat").target(NAME).pay().pass_all();
        s.pass()
            .pass()
            .cast("Test Switch")
            .target("Test Spark Rat")
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::MayAbility));
        assert!(s.find(C, Exile, "Island").is_some());
        s.pick("land choice", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert!(s.find(A, Hand, "Test Promise").is_some());
        if accept {
            let land = s.find(C, Battlefield, "Island").unwrap();
            assert_eq!(controller_of(&s.st, land), B);
            assert_eq!(s.st.player(B).lands_played_this_turn, 0);
        } else {
            assert!(s.find(C, Exile, "Island").is_some());
        }
    }
}

#[test]
fn empty_hands_and_unaffordable_extra_costs_never_offer_a_cast() {
    for count in [0, 1] {
        let mut sc = setup();
        sc.card(A, Battlefield, "Test Spark Rat");
        sc.cards(A, Hand, &vec!["Test High Bid"; count]);
        let mut s = Script::new(sc.build());
        s.activate("Test Spark Rat")
            .target(NAME)
            .pay()
            .pass_all()
            .pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.exile.len(), count);
    }
}

#[test]
fn the_random_pick_reveals_no_other_cards() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Spark Rat");
    let original = sc.cards(A, Hand, &["Test Promise", "Test Promise", "Test Promise"]);
    let start = sc.build();
    let mut s = Script::new(start.clone());
    s.activate("Test Spark Rat")
        .target(NAME)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
    for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
        let told = EventView::new(&start, seat).redact(&s.events);
        assert!(!told.iter().any(|e|matches!(e,Event::Identified{object,..} if original.contains(object) && s.st.zones.hands[0].contains(object))));
        assert!(
            !told
                .iter()
                .any(|e| matches!(e, Event::Revealed { .. } | Event::LookedAt { .. }))
        );
    }
}

#[test]
fn mismatched_sources_and_follow_ups_are_rejected() {
    for (key, value) in [
        ("TriggeredSourceController", "TriggeredTargetController"),
        ("AtRandom$ True", "AtRandom$ False"),
        ("Mandatory$ True", "Mandatory$ False"),
        ("Land.IsRemembered", "Creature.IsRemembered"),
        ("GainControl$ True", "GainControl$ False"),
        ("Controller$ You", "Controller$ Opponent"),
        ("ValidSA$ Spell", "ValidSA$ Spell.cmcLE3"),
        (
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Unknown",
        ),
        ("Otherwise,", "Instead,"),
    ] {
        let bad = FERRET.replace(key, value);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn use_the_front_in_exile_to_choose_the_branch_then_permit_any_legal_spell_face() {
    let echo = "Name:Test Long Echo\nManaCost:8 U\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
    for land in [false, true] {
        let front = if land {
            "ManaCost:no cost\nTypes:Land"
        } else {
            "ManaCost:7\nTypes:Artifact"
        };
        let card = format!(
            "Name:Test Mirror\n{front}\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\n{echo}"
        );
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[FERRET, ZAP, &card], &[]),
            1226,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 4);
        }
        sc.card(B, Battlefield, NAME);
        sc.cards(A, Hand, &["Test Flashbolt", "Test Mirror"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Flashbolt")
            .target(NAME)
            .pay()
            .pass_all()
            .pass_all();
        if land {
            assert_eq!(s.kind(), ChoiceKind::MayAbility);
            s.pick("leave", |_, o| matches!(o, OptionDesc::Decline));
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.find(A, Exile, "Test Mirror").is_some());
        } else {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            s.cast_face("Test Long Echo").pass_all();
            assert_eq!(s.st.player(B).life, 45);
        }
    }
}
