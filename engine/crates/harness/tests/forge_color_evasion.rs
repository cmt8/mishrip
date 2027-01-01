//! D-719. See docs/rules-notes/d719-color-evasion.md.
use card_model::{ChoiceOf, Color, Keyword, Quality, TargetFilter, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    targeting::is_legal, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ward Weaver";
const WEAVER: &str = "Name:Test Ward Weaver\nManaCost:W\nTypes:Creature Spider\nPT:1/1\n\
A:AB$ ChooseColor | Cost$ WP T | Defined$ You | SubAbility$ Grant | SpellDescription$ Text.\n\
SVar:Grant:DB$ Pump | Defined$ Targeted | ValidTgts$ Creature.YouCtrl+Other | KW$ Hexproof:ChosenColor & Toxic:1 | DefinedKW$ ChosenColor | SubAbility$ Protect\n\
SVar:Protect:DB$ Effect | RememberObjects$ Targeted | StaticAbilities$ Unseen | SubAbility$ End\n\
SVar:Unseen:Mode$ CantBlockBy | ValidAttacker$ Creature.IsRemembered | ValidBlocker$ Creature.ChosenColor | Description$ Text.\n\
SVar:End:DB$ Cleanup | ClearChosenColor$ True\nOracle:Choose a color. Another target creature you control gains toxic 1 and hexproof from that color until end of turn. It can't be blocked by creatures of that color this turn.";
const SNAKE: &str =
    "Name:Test Fang\nManaCost:B\nTypes:Creature Snake\nPT:2/2\nK:Toxic:2\nOracle:Toxic 2";
const BOTH: &str = "Name:Test Mistwing\nManaCost:U R\nTypes:Creature Bird\nPT:1/1\nOracle:";
const RED: &str = "Name:Test Ember\nManaCost:R\nTypes:Creature Cat\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test Cut Thread\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WEAVER, SNAKE, BOTH, RED, KILL], &[]),
        719,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    let source = sc.card(A, Battlefield, NAME);
    let snake = sc.card(A, Battlefield, "Test Fang");
    let both = sc.card(B, Battlefield, "Test Mistwing");
    let red = sc.card(B, Battlefield, "Test Ember");
    sc.card(B, Hand, "Test Cut Thread");
    (Script::new(sc.build()), source, snake, both, red)
}
fn choose_blue(s: &mut Script) {
    assert!(matches!(
        s.kind(),
        ChoiceKind::Choose {
            what: ChoiceOf::Color,
            ..
        }
    ));
    assert_eq!(s.options().len(), 5);
    s.pick("blue", |_, o| {
        *o == OptionDesc::Color { color: Color::Blue }
    });
}
#[test]
fn activation_chooses_after_responses_and_keeps_the_choice_off_the_source() {
    let (mut s, source, snake, both, red) = scene();
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(words.contains("Choose a color. Another target creature you control gains toxic 1 and hexproof from that color")&&words.contains("blocked by creatures of that color"),"{words}");
    s.activate(NAME);
    assert_eq!(s.options().len(), 1);
    s.target_object(snake);
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        choose_blue(game);
        let c = chars(&game.st, snake);
        assert!(c.has(Keyword::HexproofFrom(Quality::Color(Color::Blue))));
        assert_eq!(Keyword::total_toxic(&c.keywords), 3);
        assert!(game.st.object(source).chosen.is_empty());
        for (actor, from, legal) in [(A, both, true), (B, both, false), (B, red, true)] {
            assert_eq!(
                is_legal(
                    &game.st,
                    &TargetFilter::Creature,
                    Target::Object(snake),
                    actor,
                    None,
                    Some(from)
                ),
                legal
            );
        }
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn restriction_remains_after_source_dies_and_checks_blocker_colors() {
    let (mut s, source, snake, both, red) = scene();
    s.activate(NAME)
        .target_object(snake)
        .pass()
        .cast("Test Cut Thread")
        .target_object(source)
        .pass_all()
        .pass_all();
    choose_blue(&mut s);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mut asked = false;
    for _ in 0..80 {
        if s.st.turn.active == B {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick(
                "attack",
                |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==snake),
            ),
            ChoiceKind::DeclareBlockers => {
                assert!(!s.has(|_, o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==both)));
                assert!(s.has(|_, o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==red)));
                asked = true;
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    assert!(asked);
    assert_eq!(s.st.turn.active, B);
    assert_eq!(
        s.st.player(B).counters_of(card_model::CounterKind::POISON),
        3
    );
    let c = chars(&s.st, snake);
    assert!(!c.has(Keyword::HexproofFrom(Quality::Color(Color::Blue))));
    assert_eq!(Keyword::total_toxic(&c.keywords), 2);
}
#[test]
fn losing_the_only_target_skips_the_color_choice() {
    let (mut s, _, snake, _, _) = scene();
    s.activate(NAME)
        .target_object(snake)
        .pass()
        .cast("Test Cut Thread")
        .target_object(snake)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn mismatched_color_uses_remain_blocked() {
    for bad in [
        WEAVER.replace("DefinedKW$ ChosenColor", "DefinedKW$ Red"),
        WEAVER.replace("Creature.ChosenColor", "Creature.Red"),
        WEAVER.replace("Toxic:1", "Toxic:0"),
        WEAVER.replace("Creature.YouCtrl+Other", "Player"),
        WEAVER.replace("ClearChosenColor$ True", "ClearChosenColor$ False"),
        WEAVER.replace("RememberObjects$ Targeted", "RememberObjects$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
