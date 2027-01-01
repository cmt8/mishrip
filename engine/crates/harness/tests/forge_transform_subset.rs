//! D-2518. CR 205.3d, 608.2d, 701.27, 702.145.
//! See docs/rules-notes/d2518-transform-subset.md.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, step,
    testing::Scenario, turn::TimeOfDay::Night, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CHANGE: &str = "Name:Test Wild Hour\nManaCost:0\nTypes:Instant\n\
 A:SP$ DayTime | Value$ Night | SubAbility$ Wake | SpellDescription$ Text.\n\
 SVar:Wake:DB$ SetState | MinAmount$ 0 | Amount$ Many | Choices$ Human.Werewolf+YouCtrl+CanTransform | ChoiceTitle$ Text. | Mode$ Transform\n\
 SVar:Many:Count$Valid Human.Werewolf+YouCtrl+CanTransform\n\
 Oracle:It becomes night. Then transform any number of Human Werewolves you control.";
const OLD: &str = "Name:Test Farm Hand\nManaCost:2\nTypes:Creature Human Werewolf\nPT:2/1\nK:Shroud\n\
 AlternateMode:DoubleFaced\nOracle:Shroud\n\nALTERNATE\n\n\
 Name:Test Forest Hunter\nManaCost:no cost\nTypes:Creature Werewolf\nPT:4/2\nOracle:";
const BOUND: &str = "Name:Test Meadow Hand\nManaCost:2\nTypes:Creature Human Werewolf\nPT:1/1\nK:Daybound\n\
 AlternateMode:DoubleFaced\nOracle:Daybound\n\nALTERNATE\n\n\
 Name:Test Night Hunter\nManaCost:no cost\nTypes:Creature Human Werewolf\nPT:5/4\nK:Nightbound\nOracle:Nightbound";
const RELIC: &str = "Name:Test Timber Bell\nManaCost:2\nTypes:Kindred Artifact Human Werewolf\n\
 AlternateMode:DoubleFaced\nOracle:\n\nALTERNATE\n\nName:Test Iron Bell\nManaCost:no cost\nTypes:Artifact\nOracle:";
const SINGLE: &str =
    "Name:Test Tree Keeper\nManaCost:1\nTypes:Creature Human Werewolf\nPT:1/1\nOracle:";
const HUMAN: &str = "Name:Test Fieldsman\nManaCost:0\nTypes:Creature Human\nPT:1/1\n\
 AlternateMode:DoubleFaced\nOracle:\n\nALTERNATE\n\nName:Test Farmer\nManaCost:no cost\nTypes:Creature Human\nPT:3/3\nOracle:";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CHANGE, OLD, BOUND, RELIC, SINGLE, HUMAN], &[]),
        2518,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 12);
    }
    sc.card(A, Hand, "Test Wild Hour");
    sc
}
#[test]
fn cr_608_2c_after_the_automatic_transforms_only_the_live_eligible_group_is_offered() {
    let mut sc = scene();
    let bound = sc.card(A, Battlefield, "Test Meadow Hand");
    let chosen = sc.card(A, Battlefield, "Test Farm Hand");
    sc.counters(chosen, PlusOne, 2);
    let bell = sc.card(A, Battlefield, "Test Timber Bell");
    let ineligible = [
        sc.card(B, Battlefield, "Test Farm Hand"),
        sc.card(A, Battlefield, "Test Fieldsman"),
        sc.card(A, Battlefield, "Test Tree Keeper"),
    ];
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Wild Hour").unwrap())).join(" ");
    assert!(
        text.contains("transform any number of Human Werewolves you control"),
        "{text}"
    );
    s.cast("Test Wild Hour").pay().pass_all();
    assert_eq!(s.st.time_of_day, Some(Night));
    assert_eq!(s.st.object(bound).face, 1);
    assert_eq!(s.kind(), ChoiceKind::TransformChoice);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Card { card: chosen },
            OptionDesc::Card { card: bell }
        ]
    );
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![0, 0])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let n = s.events.len();
    s.respond(Response::Pick(vec![1, 0]));
    replay.respond(Response::Pick(vec![0, 1]));
    assert_eq!(&s.events[n..], replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    for id in [chosen, bell, bound] {
        assert_eq!(s.st.object(id).face, 1);
    }
    for id in ineligible {
        assert_eq!(s.st.object(id).face, 0);
    }
    assert_eq!(s.st.object(chosen).counters_of(PlusOne), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 3);
    assert!(s.st.stack.is_empty());
}

#[test]
fn cr_608_2d_zero_and_proper_subsets_including_with_just_one_candidate() {
    for (count, n) in [(0, 0), (1, 0), (1, 1), (3, 2)] {
        let mut sc = scene();
        sc.st.time_of_day = Some(Night);
        let ids = sc.cards(A, Battlefield, &vec!["Test Farm Hand"; count]);
        let mut s = Script::new(sc.build());
        s.cast("Test Wild Hour").pay().pass_all();
        if count > 0 {
            assert_eq!(s.kind(), ChoiceKind::TransformChoice);
            s.respond(Response::Pick((0..n).collect()));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), n);
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(s.st.object(*id).face, u8::from(i < n));
        }
    }
}
#[test]
fn reject_mismatched_scope_count_and_selection() {
    for bad in [
        CHANGE.replace("MinAmount$ 0", "MinAmount$ 1"),
        CHANGE.replace("MinAmount$ 0", "MinAmount$ 0 | Mandatory$ True"),
        CHANGE.replace("Amount$ Many", "Amount$ 1"),
        CHANGE.replace("Count$Valid Human.", "Count$Valid Elf."),
        CHANGE.replace("Human.Werewolf+YouCtrl", "Human.Werewolf+OppCtrl"),
        CHANGE.replace("Human.Werewolf", "Human.Plains"),
        CHANGE.replace("Human Werewolves", "Humans or Werewolves"),
        CHANGE.replace("any number of", "one of"),
        CHANGE.replace("+CanTransform", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
