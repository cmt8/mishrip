//! D-1781. CR 603.4, 608.2h, 707.9a. Token status isn't copiable.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MASK:&str="Name:Test Sprouting Mask
ManaCost:0
Types:Creature Shapeshifter
PT:1/1
K:Flash
K:ETBReplacement:Copy:Mask:Optional
SVar:Mask:DB$ Clone | Choices$ Creature.Other | AddTriggers$ Bud | AddSVars$ Bud,Echo | SpellDescription$ Text.
SVar:Bud:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | IsPresent$ Card.Self+!token | Execute$ Echo | TriggerDescription$ Text.
SVar:Echo:DB$ CopyPermanent | Defined$ Self
Oracle:Text.";
const GLASS: &str = "Name:Test Blank Glass
ManaCost:0
Types:Creature Shapeshifter
PT:1/1
K:Flash
K:ETBReplacement:Copy:Mask:Optional
SVar:Mask:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.
Oracle:Text.";
const FOX: &str = "Name:Test Hillside Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/4\nOracle:";
const BOUNCE: &str = "Name:Test Hill Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const FADE: &str = "Name:Test Hill Mist\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scenario(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, GLASS, FOX, BOUNCE, FADE], &[]),
        1781,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.cards(
        A,
        Hand,
        &["Test Hill Wind", "Test Hill Mist", "Test Blank Glass"],
    );
    sc
}
fn choose(s: &mut Script, model: ObjectId) {
    s.pick("model", |_, o| *o == OptionDesc::Card { card: model });
}
fn setup(model_token: bool) -> (Script, ObjectId) {
    let mut sc = scenario(MASK);
    let fox = sc.card(B, Battlefield, "Test Hillside Fox");
    sc.st.objects.get_mut(&fox).unwrap().is_token = model_token;
    let spell = sc.card(A, Hand, "Test Sprouting Mask");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("upkeep") && text.contains("isn't a token") && text.contains("copy"),
        "{text}"
    );
    s.pass().cast("Test Sprouting Mask").pass_all();
    choose(&mut s, fox);
    let id = s.find(A, Battlefield, "Test Sprouting Mask").unwrap();
    assert!(!s.st.object(id).is_token);
    assert!(chars(&s.st, id).has_subtype("Fox"));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    (s, id)
}
fn our_tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token && chars(&s.st, id).controller == A)
        .collect()
}
fn next_upkeep(s: &mut Script) {
    for _ in 0..90 {
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
        if s.st.turn.active == A && s.st.turn.step == Step::Upkeep && s.st.turn.turn_number > 2 {
            return;
        }
    }
    panic!("missing upkeep");
}
#[test]
fn a_token_inherits_the_ability_but_only_another_card_can_trigger_it() {
    let (mut s, original) = setup(true);
    s.pass_all();
    let token = our_tokens(&s)[0];
    assert_eq!(chars(&s.st, token).power, Some(3));
    s.cast("Test Blank Glass").pass_all();
    choose(&mut s, token);
    let glass = s.find(A, Battlefield, "Test Blank Glass").unwrap();
    s.cast("Test Hill Wind").target_object(original).pass_all();
    next_upkeep(&mut s);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    assert!(
        matches!(s.st.stack[0].kind,engine_core::stack::StackKind::Ability {source,..} if source==glass)
    );
    s.pass_all();
    assert_eq!(our_tokens(&s).len(), 2);
    s.st.check_invariants().unwrap();
}
#[test]
fn departed_or_phased_out_copies_use_their_last_copiable_values() {
    for leave in ["Test Hill Wind", "Test Hill Mist"] {
        let (mut s, id) = setup(false);
        s.cast(leave).target_object(id).pass_all();
        assert!(!s.st.still_there(id));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            let tokens = our_tokens(g);
            assert_eq!(tokens.len(), 1);
            assert_eq!(chars(&g.st, tokens[0]).name, "Test Hillside Fox");
            assert_eq!(chars(&g.st, tokens[0]).power, Some(3));
            g.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn token_only_conditions_keep_the_real_status_when_the_source_leaves() {
    let watch="Name:Test Hillside Echo
ManaCost:0
Types:Creature Spirit
PT:1/3
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | IsPresent$ Card.Self+token | Execute$ Reward | TriggerDescription$ Text.
SVar:Reward:DB$ GainLife | LifeAmount$ 2
Oracle:Text.";
    let mut sc = scenario(watch);
    sc.card(A, Battlefield, "Test Hillside Echo");
    let token = sc.card(A, Battlefield, "Test Hillside Echo");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Hill Wind").target_object(token).pass_all();
    assert!(s.st.stack[0].facts.source_token);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    restored.pass_all();
    assert_eq!(restored.st.player(A).life, 42);
}
#[test]
fn an_unknown_or_nonbattlefield_predicate_cannot_disappear() {
    for bad in [
        MASK.replace("!token", "!imaginary"),
        MASK.replace("!token", "!token+attacking"),
        MASK.replace("!token", "!token | PresentZone$ Graveyard"),
        MASK.replace("!token", "!token | PresentCompare$ EQ0"),
        MASK.replace("Bud,Echo", "Bud,Echo,Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
