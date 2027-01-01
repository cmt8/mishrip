//! D-845. Each opponent supplies an optional target and an optional return.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars, player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Lantern Spirit";
const SPIRIT: &str = "Name:Test Lantern Spirit\nManaCost:0\nTypes:Creature Spirit\nPT:1/1\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Recover | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Recover:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | ValidTgts$ Creature.OppCtrl | TgtZone$ Graveyard | TargetMin$ 0 | TargetMax$ Seats | TargetsForEachPlayer$ True\n\
SVar:Seats:PlayerCountOpponents$Amount\n\
Oracle:When Test Lantern Spirit enters, for each opponent, you may put up to one target creature card from that player's graveyard onto the battlefield under your control.";
const CAT: &str = "Name:Test Lantern Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/2\nOracle:Text.";
const BIRD: &str = "Name:Test Lantern Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:Text.";
const REMOVE: &str = "Name:Test Lantern Clear\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Lantern Veil\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPIRIT, CAT, BIRD, REMOVE, SHIELD], &[]),
        845,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Graveyard, "Forest");
    }
    sc.card(A, Graveyard, "Test Lantern Cat");
    let cat = sc.card(B, Graveyard, "Test Lantern Cat");
    let other = sc.card(B, Graveyard, "Test Lantern Bird");
    let bird = sc.card(C, Graveyard, "Test Lantern Bird");
    sc.card(B, Battlefield, "Test Lantern Veil");
    sc.cards(A, Hand, &[NAME, "Test Lantern Clear", "Test Lantern Clear"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(text.contains("for each opponent, you may put up to one target creature card from that player's graveyard onto the battlefield under your control"),"{text}");
    s.cast(NAME).pass_all();
    assert_eq!(
        s.options(),
        [cat, other].map(|id| OptionDesc::Target {
            target: Target::Object(id)
        })
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    (s, cat, bird)
}
#[test]
fn choose_each_return_independently_after_both_targets_are_known() {
    for picks in [vec![], vec![0], vec![1], vec![0, 1]] {
        let (mut s, cat, bird) = scene();
        s.target_object(cat).target_object(bird);
        assert_eq!(
            player_view(&s.st, C).stack[0].targets,
            [Target::Object(cat), Target::Object(bird)]
        );
        s.pass_all();
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCards));
        assert_eq!(
            s.options(),
            [cat, bird].map(|card| OptionDesc::Card { card })
        );
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(picks.clone()));
            for (i, (owner, name)) in [(B, "Test Lantern Cat"), (C, "Test Lantern Bird")]
                .into_iter()
                .enumerate()
            {
                assert_eq!(g.find(owner, Graveyard, name).is_none(), picks.contains(&i));
                if picks.contains(&i) {
                    let id = g.find(owner, Battlefield, name).unwrap();
                    assert_eq!(chars(&g.st, id).controller, A);
                    assert_eq!(g.st.object(id).owner, owner);
                }
            }
        }
        assert_eq!(&s.events[mark..], &saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn skipped_and_departed_cards_do_not_appear_at_resolution() {
    for skip in [false, true] {
        let (mut s, cat, bird) = scene();
        if skip {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(cat);
        }
        s.target_object(bird);
        if !skip {
            s.cast("Test Lantern Clear").target_object(cat).pass_all();
        }
        s.pass_all();
        assert_eq!(s.options(), [OptionDesc::Card { card: bird }]);
        s.respond(Response::Pick(vec![0]));
        assert!(s.find(C, Battlefield, "Test Lantern Bird").is_some());
        assert!(s.find(B, Battlefield, "Test Lantern Cat").is_none());
    }
}
#[test]
fn choosing_none_and_losing_all_targets_are_different() {
    for chose in [false, true] {
        let (mut s, cat, _) = scene();
        if chose {
            s.target_object(cat);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.respond(Response::Pick(vec![]));
        if chose {
            s.cast("Test Lantern Clear").target_object(cat).pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(chose)
        );
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn different_choice_scope_recipient_or_player_count_is_not_inferred() {
    for bad in [
        SPIRIT.replace("for each opponent, you may", "you may, for each opponent,"),
        SPIRIT.replace("GainControl$ True", "GainControl$ False"),
        SPIRIT.replace("PlayerCountOpponents$Amount", "PlayerCountPlayers$Amount"),
        SPIRIT.replace("Creature.OppCtrl", "Creature.YouCtrl"),
        SPIRIT.replace("TargetsForEachPlayer$ True", "TargetsForEachPlayer$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
