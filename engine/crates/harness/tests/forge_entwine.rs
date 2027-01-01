//! Entwine, CR 702.42, 700.2, 601.2. See docs/rules-notes/d177-entwine.md.
use card_model::OptionalCostKind::Entwine;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const NAME: &str = "Test Braid";
const FOUR: &str = "Name:Test Braid\nManaCost:U\nTypes:Instant\nK:Entwine:2\n\
    A:SP$ Charm | Choices$ Small,Medium,Large,Giant | CharmNum$ 2\n\
    SVar:Small:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\n\
    SVar:Medium:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\n\
    SVar:Large:DB$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\n\
    SVar:Giant:DB$ GainLife | LifeAmount$ 8 | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Braid\nManaCost:U\nTypes:Instant\nK:Entwine:2\n\
    A:SP$ Charm | Choices$ Rest,Wake\n\
    SVar:Rest:DB$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\n\
    SVar:Wake:DB$ Untap | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Depart\nManaCost:0\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BAT: &str = "Name:Test Dozing Bat\nManaCost:B\nTypes:Creature Bat\nPT:1/2\nOracle:Text.";
const MIRROR: &str = "Name:Test Repeat\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";

fn scenario(script: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[script, BAT, MIRROR, REMOVE], &[]),
        177,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P, Step::PrecombatMain);
    for _ in 0..lands {
        sc.card(P, Battlefield, "Island");
    }
    sc.card(P, Hand, NAME);
    sc
}

fn entwine(s: &mut Script, pay: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Entwine));
    s.pick("entwine decision", |_, o| {
        if pay {
            matches!(o, OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    });
}

#[test]
fn choose_exactly_two_or_pay_for_all_four() {
    for (mana, paid) in [(1, false), (3, false), (3, true)] {
        let mut s = Script::new(scenario(FOUR, mana).build());
        let card = s.find(P, Hand, NAME).unwrap();
        assert!(
            card_model::describe::rules_text(s.st.card_def(card))
                .iter()
                .any(|t| t.contains("Entwine {2}"))
        );
        s.cast(NAME);
        if mana == 3 {
            entwine(&mut s, paid);
        }
        if !paid {
            assert_eq!(s.kind(), ChoiceKind::ChooseModes);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
            assert!(
                s.decision()
                    .validate(&Response::Pick(vec![0, 1, 2]))
                    .is_err()
            );
            s.respond(Response::Pick(vec![3, 0]));
        }
        s.pay();
        let spell = &s.st.stack[0];
        assert_eq!(spell.optional, paid.then_some(Entwine));
        assert_eq!(
            spell.modes,
            if paid { vec![0, 1, 2, 3] } else { vec![0, 3] }
        );
        assert_eq!(s.count(|e| matches!(e, Event::ModesChosen { .. })), 1);
        assert_eq!(
            s.count(|e| matches!(e, Event::Tapped { .. })),
            if paid { 3 } else { 1 }
        );
        s.pass_all();
        assert_eq!(s.st.player(P).life, if paid { 55 } else { 49 });
    }
}

#[test]
fn all_modes_need_legal_targets_and_the_same_object_can_serve_twice() {
    let mut s = Script::new(scenario(TWO, 3).build());
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    assert_eq!(s.options(), &[OptionDesc::Mode { index: 1 }]);
    s.mode(1).target("Island").pay().pass_all();

    let mut sc = scenario(TWO, 3);
    let bat = sc.card(Q, Battlefield, "Test Dozing Bat");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    entwine(&mut s, true);
    s.target_object(bat).target_object(bat).pay().pass_all();
    assert_eq!(
        s.count(|e| matches!(e, Event::Tapped{object,..} if *object==bat)),
        1
    );
    assert!(!s.st.object(bat).tapped);
}

#[test]
fn one_illegal_target_does_not_cancel_the_other_mode() {
    let mut sc = scenario(TWO, 3);
    let bat = sc.card(Q, Battlefield, "Test Dozing Bat");
    let land = sc.card(Q, Battlefield, "Swamp");
    sc.tapped(land);
    sc.card(P, Hand, "Test Depart");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    entwine(&mut s, true);
    s.target_object(bat).target_object(land).pay();
    s.cast("Test Depart").target_object(bat).pay().pass_all();
    assert!(s.st.object(land).tapped);
    s.pass_all();
    assert!(!s.st.object(land).tapped);
}

#[test]
fn a_copy_inherits_the_modes_and_entwine_decision() {
    let mut sc = scenario(FOUR, 3);
    sc.card(P, Hand, "Test Repeat");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    entwine(&mut s, true);
    s.pay().cast("Test Repeat").target(NAME).pay().pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(
        s.st.stack
            .iter()
            .all(|obj| obj.optional == Some(Entwine) && obj.modes == [0, 1, 2, 3])
    );
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P).life, 70);
}

#[test]
fn sacrifice_after_using_the_land_for_mana() {
    let card = FOUR.replace("Entwine:2", "Entwine:Sac<2/Land>");
    let mut s = Script::new(scenario(&card, 1).build());
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    let mut s = Script::new(scenario(&card, 2).build());
    s.cast(NAME);
    entwine(&mut s, true);
    s.pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.respond(Response::Pick(vec![0, 1]))
        .keep_graveyard_order()
        .pass_all();
    assert!(s.st.zones.battlefield.is_empty());
    assert_eq!(s.st.player(P).life, 55);
}

#[test]
fn reject_nonmodal_spells_ambiguous_mode_counts_and_multiple_payments() {
    for card in [
        MIRROR.replace("A:SP", "K:Entwine:2\nA:SP"),
        FOUR.replace("CharmNum$ 2", "CharmNum$ 4"),
        FOUR.replace("CharmNum$ 2", "MinCharmNum$ 1 | CharmNum$ 2"),
        FOUR.replace("Entwine:2", "Entwine:2\nK:Buyback:1"),
        FOUR.replace("Entwine:2", "Entwine:X"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
