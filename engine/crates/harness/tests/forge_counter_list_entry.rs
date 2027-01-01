//! D-2007. Counters placed during resolution and on library entry.
use card_model::{CounterKind as K, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Valley Sage";
const SAGE: &str = "Name:Test Valley Sage\nManaCost:1 U\nTypes:Legendary Planeswalker Jace\nLoyalty:4\n\
 A:AB$ PutCounter | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | CounterTypes$ P1P1,ChosenFromList | TypeList$ Haste,First Strike,Trample | SpellDescription$ Text.\nOracle:Text.";
const DIG: &str = "Name:Test Valley Sage\nManaCost:1 U\nTypes:Legendary Planeswalker Jace\nLoyalty:4\n\
 A:AB$ Dig | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | DigNum$ 3 | ChangeNum$ 1 | Optional$ True | ChangeValid$ Permanent.cmcLE2 | DestinationZone$ Battlefield | WithCounters$ Shield | PrimaryPrompt$ Pick a card | RestRandomOrder$ True | SpellDescription$ Text.\nOracle:Look at the top three cards of your library. You may put a small permanent onto the battlefield. Put the rest on the bottom of your library in a random order.";
const FOX: &str = "Name:Test Valley Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
const LARGE: &str = "Name:Test Valley Bear\nManaCost:3\nTypes:Creature Bear\nPT:2/3\nOracle:";
const LOCK: &str = "Name:Test Valley Ice\nManaCost:2\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidCard$ Creature.YouCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const CRACK: &str = "Name:Test Shatter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, FOX, LARGE, LOCK, CRACK], &[]),
        2007,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, K::LOYALTY, 4);
    sc.card(A, Hand, "Test Shatter");
    sc
}
#[test]
fn cr_608_2d_choose_once_before_both_placements_and_respect_the_prohibition() {
    for locked in [false, true] {
        let mut sc = scene(SAGE);
        let fox = sc.card(A, Battlefield, "Test Valley Fox");
        if locked {
            sc.card(A, Battlefield, "Test Valley Ice");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("+1/+1 counter")
                && text.contains("first strike counter")
                && text.contains("up to one"),
            "{text}"
        );
        s.activate(NAME).target_object(fox).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCounter);
        assert_eq!(s.options().len(), 3);
        assert_eq!(s.st.object(fox).counters_of(K::PlusOne), 0);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("grant",|_,o|matches!(o,OptionDesc::ExistingCounter{kind,..} if Some(*kind)==K::of_keyword(Keyword::FirstStrike)));
            assert_eq!(g.st.object(fox).counters_of(K::PlusOne), u32::from(!locked));
            assert!(chars(&g.st, fox).has(Keyword::FirstStrike));
            assert!(!chars(&g.st, fox).has(Keyword::Haste));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_608_2b_no_target_or_lost_target_skips_the_list() {
    for choose in [false, true] {
        let mut sc = scene(SAGE);
        let fox = sc.card(A, Battlefield, "Test Valley Fox");
        let mut s = Script::new(sc.build());
        s.activate(NAME);
        if choose {
            s.target_object(fox)
                .pay()
                .cast("Test Shatter")
                .target_object(fox)
                .pass_all();
        } else {
            s.respond(Response::Pick(vec![])).pay();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        let sage = s.find(A, Battlefield, NAME).unwrap();
        assert_eq!(s.st.object(sage).counters_of(K::LOYALTY), 5);
    }
}
#[test]
fn cr_122_1c_and_6_only_the_card_chosen_from_the_private_look_has_a_shield() {
    for choose in [false, true] {
        let mut sc = scene(DIG);
        let top = sc.cards(A, Library, &["Test Shatter", "Test Valley Bear", "Forest"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("shield counter") && text.contains("random order"),
            "{text}"
        );
        s.activate(NAME).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options(), [OptionDesc::Card { card: top[2] }]);
        assert!(player_view(&s.st, B).decision.is_none());
        s.respond(Response::Pick(if choose { vec![0] } else { vec![] }));
        let lib = s.st.zones.list(Library, A);
        assert!(
            lib[..3 - usize::from(choose)]
                .iter()
                .all(|id| top.contains(id))
        );
        if choose {
            let land = s.find(A, Battlefield, "Forest").unwrap();
            assert_eq!(s.st.object(land).counters_of(K::SHIELD), 1);
            s.cast("Test Shatter").target_object(land).pass_all();
            assert!(s.st.still_there(land));
            assert_eq!(s.st.object(land).counters_of(K::SHIELD), 0);
        } else {
            assert!(s.find(A, Battlefield, "Forest").is_none());
        }
    }
}
#[test]
fn reject_unknown_pair_extra_target_and_incompatible_destination() {
    for bad in [
        SAGE.replace("ChosenFromList", "ChosenFromList,P1P1"),
        SAGE.replace("TypeList$ Haste", "TypeList$ P1P1"),
        SAGE.replace("TypeList$ Haste", "TypeList$ Trample"),
        SAGE.replace("TargetMax$ 1", "TargetMax$ 2"),
        SAGE.replace("TypeList$", "CounterNum$ 2 | TypeList$"),
        DIG.replace("WithCounters$ Shield", "WithCounters$ UnknownCounter"),
        DIG.replace("DestinationZone$ Battlefield", "DestinationZone$ Hand"),
        DIG.replace("ChangeNum$ 1", "ChangeNum$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
