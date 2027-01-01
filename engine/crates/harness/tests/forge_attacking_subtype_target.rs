//! D-1392. See docs/rules-notes/d1392-attacking-subtype-target.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Night Shrine";
const SHRINE: &str = "Name:Test Night Shrine\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ AttackersDeclared | Execute$ Teach | TriggerZones$ Battlefield | AttackingPlayer$ You | TriggerDescription$ Text.\n\
 SVar:Teach:DB$ Animate | ValidTgts$ Creature.Fox+attacking+nonSpirit | Types$ Spirit | Triggers$ Lost | Duration$ Permanent\n\
 SVar:Lost:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Learn | TriggerDescription$ Text.\n\
 SVar:Learn:DB$ Draw | Defined$ You | NumCards$ 1 | SubAbility$ Make\n\
 SVar:Make:DB$ Token | TokenScript$ test_wisp | TokenOwner$ You | TokenTapped$ True\nOracle:Whenever you attack, target attacking Fox that isn't a Spirit becomes a Spirit in addition to its other types. It gains \"When this creature dies, draw a card and create a tapped 1/1 blue Spirit creature token.\"";
const WISP: (&str, &str) = (
    "test_wisp",
    "Name:Test Wisp Token\nManaCost:no cost\nColors:blue\nTypes:Creature Spirit\nPT:1/1\nOracle:",
);
const MIRROR: &str = "Name:Test Shrine Mirror\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability. You may choose new targets for the copy.";
const KILL: &str = "Name:Test Snow\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Lost Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const OTHER: &str = "Name:Test Small Sparrow\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const BOTH: &str = "Name:Test Mist Fox\nManaCost:2\nTypes:Creature Fox Spirit\nPT:1/1\nOracle:";

fn scene() -> (Script, [ObjectId; 2]) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHRINE, FOX, OTHER, BOTH, MIRROR, KILL], &[WISP]),
        1392,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, "Test Shrine Mirror");
    let ids = sc.cards(
        A,
        Battlefield,
        &[
            "Test Lost Fox",
            "Test Lost Fox",
            "Test Mist Fox",
            "Test Small Sparrow",
            "Test Lost Fox",
        ],
    );
    sc.cards(A, Hand, &["Test Snow"; 2]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("attacking")
            && words.contains("Fox")
            && words.contains("Spirit")
            && !words.contains("you control"),
        "{words}"
    );
    s.pass_all();
    for attacker in &ids[..4] {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: *attacker,
                defender: B,
            }
        });
    }
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.options().len(), 2);
    s.target_object(ids[0]);
    (s, [ids[0], ids[1]])
}
#[test]
fn the_defending_player_can_copy_and_retarget_the_trigger() {
    for same in [false, true] {
        let (mut s, foxes) = scene();
        let ability = s.st.stack[0].id;
        s.pass()
            .activate("Test Shrine Mirror")
            .target_object(ability)
            .pay()
            .pass_all();
        assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
        assert_eq!(s.who(), B);
        assert_eq!(s.options().len(), 2);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let chosen = foxes[usize::from(!same)];
            g.target_object(chosen).pass_all().pass_all();
            assert!(chars(&g.st, foxes[0]).has_subtype("Spirit"));
            assert_eq!(chars(&g.st, foxes[1]).has_subtype("Spirit"), !same);
            assert!(chars(&g.st, chosen).has_subtype("Fox"));
            g.cast("Test Snow").target(NAME).pay().pass_all();
            for _ in 0..4 {
                g.pass_all();
            }
            assert_eq!(g.st.turn.step, Step::PostcombatMain);
            assert!(chars(&g.st, chosen).has_subtype("Spirit"));
            g.cast("Test Snow").target_object(chosen).pay().pass_all();
            assert_eq!(
                g.st.stack.len(),
                1,
                "the original must recheck the exclusion"
            );
            assert_eq!(g.st.stack[0].controller, A);
            g.pass_all();
            assert_eq!(g.st.player(A).drawn_this_turn, 1);
            assert_eq!(g.st.player(B).drawn_this_turn, 0);
            let token = g.find(A, Battlefield, "Test Wisp Token").unwrap();
            assert!(g.st.object(token).tapped);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_target_that_dies_before_resolution_has_no_grant() {
    let (mut s, foxes) = scene();
    s.cast("Test Snow")
        .target_object(foxes[0])
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    assert!(s.find(A, Battlefield, "Test Wisp Token").is_none());
}
