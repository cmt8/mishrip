//! D-822. CR 400.7j, 603.7c, 712.11a.
use card_model::Keyword;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GATE: &str = "Name:Test Scarlet Gate\nManaCost:1\nTypes:Artifact\n\
A:AB$ ChangeZone | Cost$ PayLife<1> | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature.YouCtrl | SubAbility$ Fast | RememberChanged$ True | ForgetOtherRemembered$ True | SpellDescription$ Text.\n\
SVar:Fast:DB$ Animate | Keywords$ Haste | Defined$ Remembered | Duration$ Permanent | AtEOT$ Sacrifice | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Pay 1 life: You may put a creature card from your hand onto the battlefield. That creature gains haste. Sacrifice it at the beginning of the next end step.";
const FOAL: &str = "Name:Test Foal\nManaCost:1\nTypes:Creature Horse\nPT:2/1\nOracle:";
const THORN: &str = "Name:Test Thorn\nManaCost:1\nTypes:Creature Plant\nPT:1/1\n\
A:AB$ ChangeZone | Cost$ PayLife<1> | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Back | SorcerySpeed$ True | SpellDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | ForgetOtherRemembered$ True | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nAlternateMode:DoubleFaced\nOracle:Pay 1 life: Exile this creature, then return it to the battlefield transformed under its owner's control. Activate only as a sorcery.\n\nALTERNATE\n\nName:Test Rose\nManaCost:no cost\nColors:red\nTypes:Creature Plant\nPT:3/3\nOracle:";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GATE, FOAL, THORN], &[]),
        822,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
#[test]
fn each_activation_can_be_declined_and_only_its_own_arrival_is_sacrificed() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Scarlet Gate");
    let old = sc.card(A, Battlefield, "Test Foal");
    sc.cards(A, Hand, &["Test Foal"; 2]);
    let mut s = Script::new(sc.build());
    s.activate("Test Scarlet Gate").pay().pass_all();
    assert!(player_view(&s.st, B).decision.is_none());
    s.respond(Response::Pick(vec![]));
    assert!(s.st.delayed.is_empty());
    for i in 0..2 {
        s.activate("Test Scarlet Gate")
            .pay()
            .pass_all()
            .pick("put a creature", |_, o| {
                matches!(o, OptionDesc::Card { .. })
            });
        assert_eq!(s.st.delayed.len(), i + 1);
        let id = s.st.delayed[i].objects[0];
        assert!(chars(&s.st, id).keywords.contains(&Keyword::Haste));
        assert_ne!(old, id);
    }
    assert_ne!(s.st.delayed[0].objects, s.st.delayed[1].objects);
    assert!(!chars(&s.st, old).keywords.contains(&Keyword::Haste));
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    let idx = s.events.len();
    for g in [&mut s, &mut replay] {
        for _ in 0..15 {
            if g.st.turn.active == B {
                break;
            }
            if g.decision().prim == engine_core::Primitive::Order {
                g.respond(Response::Order((0..g.options().len()).collect()));
            } else {
                g.pass_all();
            }
        }
        assert!(g.st.objects.contains_key(&old));
        assert_eq!(g.st.zones.list(Graveyard, A).len(), 2);
    }
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
    assert_eq!(&s.events[idx..], &replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn the_final_return_uses_only_the_newly_exiled_card() {
    let mut sc = setup();
    let first = sc.card(A, Battlefield, "Test Thorn");
    let other = sc.card(A, Exile, "Test Thorn");
    let mut s = Script::new(sc.build());
    s.activate("Test Thorn").pay().pass_all();
    assert!(!s.st.objects.contains_key(&first));
    assert_eq!(s.find(A, Exile, "Test Thorn"), Some(other));
    assert!(s.find(A, Battlefield, "Test Rose").is_some());
}
#[test]
fn no_clearing_when_there_are_more_readers_or_no_cleanup() {
    for bad in [
        GATE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        GATE.replace(
            "ForgetOtherRemembered$ True",
            "ForgetOtherRemembered$ False",
        ),
        THORN.replace(
            "SubAbility$ End",
            "SubAbility$ Read\nSVar:Read:DB$ GainLife | LifeAmount$ 1 | SubAbility$ End",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
