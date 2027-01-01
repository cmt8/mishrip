//! D-656. The follow-up uses only the creatures that actually gained a counter.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GROW: &str = "Name:Test Wild Seeds\nManaCost:0\nTypes:Sorcery\n\
A:SP$ PutCounter | ValidTgts$ Creature.YouCtrl | RememberPut$ True | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ MultiplyCounter | Defined$ Remembered | CounterType$ P1P1 | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nK:Overload:1\nOracle:Put a +1/+1 counter on target creature you control, then double the number of +1/+1 counters on each creature that had a +1/+1 counter put on it this way.";
const DUEL: &str = "Name:Test Start Trouble\nManaCost:0\nTypes:Sorcery\n\
A:SP$ PutCounter | ValidTgts$ Creature | RememberPut$ True | CounterType$ Double Strike | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ Goad | Defined$ Remembered | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nK:Overload:1\nOracle:Put a double strike counter on target creature, then goad each creature that had a double strike counter put on it this way.";
const BIRD: &str = "Name:Test Dawn Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const OWL: &str =
    "Name:Test Hidden Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nK:Shroud\nOracle:Shroud";
const WOLF: &str = "Name:Test Lone Wolf\nManaCost:1\nTypes:Creature Wolf\nPT:2/2\n\
S:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Plant Twice\nManaCost:1\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Repl | Description$ Text.\n\
SVar:Repl:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[BIRD, OWL, WOLF, GROW, DUEL, DOUBLE], &[]),
        656,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Plains");
    sc.cards(A, Hand, &["Test Wild Seeds", "Test Start Trouble"]);
    sc
}

#[test]
fn the_first_placement_and_the_doubling_are_independently_replaceable() {
    for all in [false, true] {
        let mut sc = setup();
        let bird = sc.card(A, Battlefield, "Test Dawn Bird");
        let owl = sc.card(A, Battlefield, "Test Hidden Owl");
        let wolf = sc.card(A, Battlefield, "Test Lone Wolf");
        let other = sc.card(B, Battlefield, "Test Dawn Bird");
        sc.card(A, Battlefield, "Test Plant Twice");
        sc.counters(bird, CounterKind::PlusOne, 1);
        sc.counters(wolf, CounterKind::PlusOne, 2);
        let mut s = Script::new(sc.build());
        if all {
            s.cast_with("Test Wild Seeds").pay();
        } else {
            s.cast("Test Wild Seeds").target_object(bird);
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        // One becomes three. Doubling places another six.
        let count = |id| s.st.object(id).counters_of(CounterKind::PlusOne);
        assert_eq!(count(bird), 9);
        assert_eq!(count(owl), if all { 6 } else { 0 });
        assert_eq!(count(wolf), 2);
        assert_eq!(count(other), 0);
    }
}

#[test]
fn goad_each_successful_recipient_once_and_skip_an_old_counter() {
    let double = CounterKind::of_keyword(Keyword::DoubleStrike).unwrap();
    for all in [false, true] {
        let mut sc = setup();
        let bird = sc.card(A, Battlefield, "Test Dawn Bird");
        let owl = sc.card(B, Battlefield, "Test Hidden Owl");
        let wolf = sc.card(B, Battlefield, "Test Lone Wolf");
        sc.counters(wolf, double, 1);
        sc.card(A, Battlefield, "Test Plant Twice");
        let mut s = Script::new(sc.build());
        let spell = s.find(A, Hand, "Test Start Trouble").unwrap();
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("goad each creature") && text.contains("double strike counter"),
            "{text}"
        );
        if all {
            s.cast_with("Test Start Trouble").pay();
        } else {
            s.cast("Test Start Trouble").target_object(bird);
        }
        s.pass_all();
        for player in [A, B] {
            let v = player_view(&s.st, player);
            for (id, n, goaded) in [
                (bird, 2, true),
                (owl, if all { 1 } else { 0 }, all),
                (wolf, 1, false),
            ] {
                assert_eq!(s.st.object(id).counters_of(double), n);
                let host = v.battlefield.iter().find(|o| o.id == id).unwrap();
                assert_eq!(host.goaded, if goaded { vec![A] } else { Vec::new() });
            }
        }
    }
}

#[test]
fn overload_does_not_need_a_legal_target() {
    let mut sc = setup();
    sc.card(B, Battlefield, "Test Dawn Bird");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Wild Seeds"));
    s.cast_with("Test Wild Seeds").pay().pass_all();
    assert!(s.st.stack.is_empty());
}

#[test]
fn reject_other_quantities_recipients_and_instructions() {
    for bad in [
        GROW.replace("CounterNum$ 1", "CounterNum$ 2"),
        GROW.replace("Defined$ Remembered", "Defined$ Self"),
        GROW.replace(
            "CounterType$ P1P1 | SubAbility",
            "CounterType$ M1M1 | SubAbility",
        ),
        DUEL.replace("RememberPut$ True", "RememberPut$ False"),
        DUEL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        DUEL.replace("DB$ Goad", "DB$ Pump"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-658. Follow an animation with counters on the same permanents.
const AWAKEN: &str = "Name:Test Bright Bells\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Animate | ValidTgts$ Artifact.nonCreature+YouCtrl | Types$ Artifact,Creature | Duration$ Permanent | Power$ 0 | Toughness$ 0 | RememberAnimated$ True | SubAbility$ Grow | SpellDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ Remembered | CounterType$ P1P1 | CounterNum$ 4 | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nK:Overload:1\nOracle:Target noncreature artifact you control becomes a 0/0 artifact creature. Put four +1/+1 counters on it.";
const BELL: &str = "Name:Test Sun Bell\nManaCost:no cost\nTypes:Artifact Land\nOracle:";
const DARK: &str = "Name:Test Hidden Bell\nManaCost:1\nTypes:Artifact\nK:Shroud\nOracle:Shroud";
const BIRD_BELL: &str =
    "Name:Test Singing Bell\nManaCost:1\nTypes:Artifact Creature Bird\nPT:1/2\nOracle:";
const FRAGILE: &str = "Name:Test Cracked Bell\nManaCost:1\nTypes:Artifact\n\
S:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
fn bells() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[AWAKEN, BELL, DARK, BIRD_BELL, FRAGILE, DOUBLE], &[]),
        658,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Plains");
    sc.card(A, Hand, "Test Bright Bells");
    sc
}

#[test]
fn animate_only_new_creatures_and_put_counters_before_state_based_actions() {
    use card_model::CardType::{Artifact, Creature, Land};
    use engine_core::{ChoiceKind, Response, layers::chars};
    for all in [false, true] {
        let mut sc = bells();
        let sun = sc.card(A, Battlefield, "Test Sun Bell");
        let hid = sc.card(A, Battlefield, "Test Hidden Bell");
        let bird = sc.card(A, Battlefield, "Test Singing Bell");
        let theirs = sc.card(B, Battlefield, "Test Sun Bell");
        sc.card(A, Battlefield, "Test Cracked Bell");
        sc.card(A, Battlefield, "Test Plant Twice");
        let mut s = Script::new(sc.build());
        if all {
            s.cast_with("Test Bright Bells").pay();
        } else {
            s.cast("Test Bright Bells").target_object(sun);
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        for _ in 0..100 {
            if s.st.turn.active == B && s.st.turn.step == Step::Upkeep {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    s.respond(Response::Pick(vec![]))
                }
                kind => panic!("unexpected {kind:?}"),
            };
        }
        assert_eq!(s.st.turn.active, B);
        let c = chars(&s.st, sun);
        assert!(c.is(Artifact) && c.is(Creature) && c.is(Land));
        assert_eq!((c.power, c.toughness), (Some(8), Some(8)));
        assert_eq!(chars(&s.st, hid).is(Creature), all);
        assert_eq!(
            s.st.object(hid).counters_of(CounterKind::PlusOne),
            if all { 8 } else { 0 }
        );
        assert_eq!(chars(&s.st, bird).power, Some(1));
        assert!(!chars(&s.st, theirs).is(Creature));
        assert!(
            s.find(
                A,
                if all { Graveyard } else { Battlefield },
                "Test Cracked Bell"
            )
            .is_some()
        );
    }
}

#[test]
fn shrouded_noncreature_is_only_eligible_when_untargeted() {
    let mut sc = bells();
    sc.card(A, Battlefield, "Test Hidden Bell");
    sc.card(A, Battlefield, "Test Singing Bell");
    sc.card(B, Battlefield, "Test Sun Bell");
    let s = Script::new(sc.build());
    assert!(!s.can_cast("Test Bright Bells"));
    assert!(s.can_cast_with("Test Bright Bells"));
    let spell = s.find(A, Hand, "Test Bright Bells").unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("0/0") && text.contains("four +1/+1 counters"),
        "{text}"
    );
}

#[test]
fn reject_other_animations_and_further_followups() {
    for bad in [
        AWAKEN.replace("nonCreature+", ""),
        AWAKEN.replace("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        AWAKEN.replace("Defined$ Remembered", "Defined$ Self"),
        AWAKEN.replace("RememberAnimated$ True", "RememberAnimated$ False"),
        AWAKEN.replace("CounterNum$ 4", "CounterNum$ X"),
        AWAKEN.replace(
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ More",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
