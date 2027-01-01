//! D-1346. Target restrictions depend on current controllers.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Dust Front";
const SPELL:&str="Name:Test Dust Front
ManaCost:0
Types:Instant
K:Tiered
A:SP$ Charm | Choices$ Calm,Gust,Storm
SVar:Calm:DB$ Destroy | PrecostDesc$ Calm | ModeCost$ 0 | ValidTgts$ Creature.tapped | SpellDescription$ Text.
SVar:Gust:DB$ Destroy | PrecostDesc$ Gust | ModeCost$ 1 | ValidTgts$ Creature.tapped | TargetMin$ 0 | TargetMax$ Seats | TargetsWithDifferentControllers$ True | SpellDescription$ Text.
SVar:Storm:DB$ DestroyAll | PrecostDesc$ Storm | ModeCost$ 2 | ValidCards$ Creature.tapped | SpellDescription$ Text.
SVar:Seats:PlayerCountPlayers$Amount
Oracle:Tiered (Choose one additional cost.)";
const FOX: &str = "Name:Test Dry Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/2\nOracle:";
const SWITCH: &str = "Name:Test Wind\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
const ECHO: &str = "Name:Test Voice\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell. You may choose new targets for the copy.";
const LURE:&str="Name:Test Dry Moth\nManaCost:0\nTypes:Creature Insect\nPT:2/4
A:AB$ ChangeTargets | Cost$ T | TargetType$ Spell,Activated,Triggered | ValidTgts$ Card,Emblem | DefinedMagnet$ Self | ChangeSingleTarget$ True | SpellDescription$ Text.\nOracle:Change a target of target spell or ability to Test Dry Moth.";
fn scene() -> (Script, [ObjectId; 6]) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, FOX, SWITCH, ECHO, LURE], &[]),
        1346,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &[NAME, "Test Wind", "Test Voice"]);
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let [a, b, c, d] = [A, B, C, B].map(|p| {
        let id = sc.card(p, Battlefield, "Test Dry Fox");
        sc.tapped(id);
        id
    });
    let e = sc.card(C, Battlefield, "Test Dry Fox");
    let f = sc.card(A, Battlefield, "Test Dry Moth");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("any number of target tapped creatures with different controllers"),
        "{text}"
    );
    s.cast(NAME).pick(
        "gust",
        |_, o| matches!(o,OptionDesc::Spree{modes,..} if modes==&[1]),
    );
    (s, [a, b, c, d, e, f])
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}
fn finish(s: &mut Script) {
    if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
        s.respond(Response::Pick(vec![]));
    }
    s.pay();
}
#[test]
fn choose_in_any_order_and_stop_at_zero_or_at_any_controller() {
    for count in 0..=3 {
        let (mut s, [a, b, c, d, e, ..]) = scene();
        assert!(offered(&s, b) && offered(&s, d) && !offered(&s, e));
        if count > 0 {
            s.target_object(d);
            assert!(offered(&s, c) && offered(&s, a) && !offered(&s, b) && !offered(&s, d));
        }
        let snap = save_json(&s.st);
        let mut restored = Script::new(load_json(&snap).unwrap());
        for g in [&mut s, &mut restored] {
            if count > 1 {
                g.target_object(a);
            }
            if count > 2 {
                g.target_object(c);
            }
            finish(g);
            g.pass_all();
            assert!(g.st.still_there(b) && g.st.still_there(e));
            assert_eq!(g.st.still_there(d), count == 0);
            assert_eq!(g.st.still_there(a), count < 2);
            assert_eq!(g.st.still_there(c), count < 3);
            assert_eq!(g.count(|e| matches!(e, Event::Fizzled { .. })), 0);
        }
        assert_eq!(save_json(&s.st), save_json(&restored.st));
    }
}
#[test]
fn moved_controller_can_still_be_unique_or_collide() {
    for (own, third) in [(false, true), (true, true), (true, false)] {
        let (mut s, [a, b, c, ..]) = scene();
        s.target_object(b);
        if own {
            s.target_object(a);
        }
        if third {
            s.target_object(c);
        }
        finish(&mut s);
        s.cast("Test Wind")
            .target_object(b)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.still_there(b), own);
        assert!(s.st.still_there(a));
        assert_eq!(s.st.still_there(c), !third);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(own && !third)
        );
    }
}
#[test]
fn copy_can_swap_controllers_but_cannot_duplicate_one() {
    let (mut s, [a, b, c, d, ..]) = scene();
    s.target_object(a).target_object(b);
    finish(&mut s);
    let original = s.st.stack[0].id;
    s.cast("Test Voice")
        .target_object(original)
        .pay()
        .pass_all();
    assert!(offered(&s, d));
    s.target_object(d);
    assert!(!offered(&s, b) && offered(&s, c) && offered(&s, a));
    s.target_object(c);
    assert_eq!(
        s.st.stack[1].targets[0],
        [Target::Object(d), Target::Object(c)]
    );
    s.pass_all().pass_all();
    for id in [a, b, c, d] {
        assert!(!s.st.still_there(id));
    }
}
#[test]
fn a_single_redirect_must_preserve_different_controllers() {
    let (mut s, [a, b, _, _, _, lure]) = scene();
    s.target_object(b).target_object(a);
    finish(&mut s);
    let original = s.st.stack[0].id;
    s.activate("Test Dry Moth")
        .target_object(original)
        .pass_all();
    assert_eq!(
        s.st.stack[0].targets[0],
        [Target::Object(b), Target::Object(lure)]
    );
}
#[test]
fn reject_other_counts_flags_and_filters() {
    for (a, b) in [
        ("PlayerCountPlayers", "PlayerCountOpponents"),
        ("TargetMin$ 0", "TargetMin$ 1"),
        (
            "TargetsWithDifferentControllers$ True",
            "TargetsWithDifferentControllers$ False",
        ),
        ("Creature.tapped", "Creature"),
        ("Gust:DB$ Destroy", "Gust:DB$ Tap"),
    ] {
        assert!(!forge_test_blockers(&SPELL.replace(a, b)).is_empty(), "{b}");
    }
}
