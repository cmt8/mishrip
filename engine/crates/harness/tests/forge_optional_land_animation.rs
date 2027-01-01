//! D-1851. Mandatory untap followed by an optional animation.
use card_model::{CardType, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sand Herald";
const RISE: &str = "Name:Test Sand Herald\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
A:AB$ Untap | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | ValidTgts$ Land.YouCtrl | SubAbility$ Wake | SpellDescription$ Text.\n\
SVar:Wake:DB$ Animate | Defined$ Targeted | Power$ 2 | Toughness$ 4 | Types$ Creature,Elemental | Keywords$ Haste & Menace | Optional$ True\nOracle:Untap target land you control. You may have it become a 2/4 Elemental creature with haste and menace until end of turn. It's still a land.";
const CALL: &str = "Name:Test Sand Herald\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
A:AB$ ChangeZone | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | Origin$ Hand,Graveyard | Destination$ Battlefield | ChangeNum$ 1 | ChangeType$ Creature.YouOwn+cmcLEX | WithCountersType$ P1P1 | WithCountersAmount$ 2 | SpellDescription$ Text.\n\
SVar:X:Count$Valid Land.YouCtrl\nOracle:You may put a creature card with mana value less than or equal to the number of lands you control from your hand or graveyard onto the battlefield with two +1/+1 counters on it.";
const SMALL: &str = "Name:Test Ember Cub\nManaCost:1\nTypes:Creature Cat\nPT:1/2\nOracle:";
const LARGE: &str = "Name:Test Ember Cat\nManaCost:2\nTypes:Creature Cat\nPT:2/3\nOracle:";
const WIND: &str = "Name:Test Cold Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
fn scene(source: &str) -> Scenario {
    assert_eq!(forge_test_blockers(source), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, SMALL, LARGE, WIND], &[]),
        1851,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let walker = sc.card(A, Battlefield, NAME);
    sc.counters(walker, CounterKind::LOYALTY, 4);
    sc.card(A, Hand, "Test Cold Retreat");
    sc.card(B, Battlefield, "Mountain");
    sc
}
#[test]
fn cr_608_2c_untap_then_choose_animation_even_when_already_untapped() {
    for (tapped, animate) in [(true, false), (true, true), (false, true)] {
        let mut sc = scene(RISE);
        let land = sc.card(A, Battlefield, "Island");
        if tapped {
            sc.tapped(land);
        }
        let mut s = Script::new(sc.build());
        let walker = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(walker)).join(" ");
        assert!(
            text.to_lowercase()
                .contains("untap target land you control")
                && text.to_lowercase().contains("you may"),
            "{text}"
        );
        s.activate(NAME);
        assert_eq!(s.options().len(), 1);
        s.target_object(land).pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        assert!(!s.st.object(land).tapped);
        assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 5);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("animate", |_, o| {
                *o == if animate {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            let c = chars(&g.st, land);
            assert!(c.is(CardType::Land));
            assert_eq!(c.is(CardType::Creature), animate);
            assert_eq!(c.has(Keyword::Haste), animate);
            assert_eq!(c.has(Keyword::Menace), animate);
            if animate {
                assert_eq!((c.power, c.toughness), (Some(2), Some(4)));
            }
            for _ in 0..20 {
                if g.st.turn.active == B {
                    break;
                }
                if g.kind() == ChoiceKind::DeclareAttackers {
                    g.respond(Response::Pick(Vec::new()));
                } else {
                    g.pass_all();
                }
            }
            assert_eq!(g.st.turn.active, B);
            assert!(!chars(&g.st, land).is(CardType::Creature));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn an_illegal_target_never_receives_the_second_choice() {
    let mut sc = scene(RISE);
    let land = sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .target_object(land)
        .cast("Test Cold Retreat")
        .target_object(land)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Hand, "Forest").is_some());
}
#[test]
fn cr_608_2h_count_lands_on_resolution_for_both_entry_zones() {
    for zone in [Hand, Graveyard] {
        let mut sc = scene(CALL);
        sc.card(A, Battlefield, "Island");
        let land = sc.card(A, Battlefield, "Forest");
        let small = sc.card(A, zone, "Test Ember Cub");
        sc.card(
            A,
            if zone == Hand { Graveyard } else { Hand },
            "Test Ember Cat",
        );
        let mut s = Script::new(sc.build());
        s.activate(NAME)
            .cast("Test Cold Retreat")
            .target_object(land)
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert!(player_view(&s.st, B).decision.is_none());
        assert_eq!(s.options(), [OptionDesc::Card { card: small }]);
        s.respond(Response::Pick(vec![0]));
        let entrant = s.find(A, Battlefield, "Test Ember Cub").unwrap();
        assert_eq!(s.st.object(entrant).counters_of(CounterKind::PlusOne), 2);
    }
}
#[test]
fn unsupported_references_and_durations_remain_blocked() {
    for (from, to) in [
        ("Targeted", "Remembered"),
        ("Optional$ True", "Optional$ True | Duration$ Permanent"),
        ("Optional$ True", "Optional$ Opponent"),
    ] {
        assert!(
            !forge_test_blockers(&RISE.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
