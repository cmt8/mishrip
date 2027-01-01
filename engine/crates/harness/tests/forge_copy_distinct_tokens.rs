//! D-2613. Distinct token names are a choice made during resolution.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SAGA: &str = "Name:Test Parade\nManaCost:2\nTypes:Enchantment Saga\n\
 K:Chapter:3:First,Second,Last\n\
 SVar:First:DB$ Token | TokenScript$ test_slate | TokenOwner$ You\n\
 SVar:Second:DB$ Token | TokenScript$ test_golem | TokenOwner$ You\n\
 SVar:Last:DB$ CopyPermanent | Choices$ Artifact.token+YouCtrl,Creature.token+YouCtrl | WithDifferentNames$ True\nOracle:Text.";
const SMALL: &str = "Name:Test Small Bird\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_bird | TokenPower$ 1 | TokenToughness$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BIG: &str = "Name:Test Large Bird\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_bird | TokenPower$ 3 | TokenToughness$ 3 | SpellDescription$ Text.\nOracle:Text.";
const GOLEM: &str = "Name:Test Sculpt\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_golem | SpellDescription$ Text.\nOracle:Text.";
const SLATE: &str = "Name:Test Carve\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_slate | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";
const TOKENS: [(&str, &str); 3] = [
    (
        "test_bird",
        "Name:Test Bird\nManaCost:no cost\nTypes:Creature Bird\nPT:*/*\nK:Shroud\nOracle:Shroud",
    ),
    (
        "test_golem",
        "Name:Test Golem\nManaCost:no cost\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:",
    ),
    (
        "test_slate",
        "Name:Test Slate\nManaCost:no cost\nTypes:Artifact\nOracle:",
    ),
];
const DOUBLE: &str = "Name:Test Twins\nManaCost:0\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SAGA, SMALL, BIG, GOLEM, SLATE, FOX, DOUBLE], &TOKENS),
        2613,
    );
    sc.turn(A, Step::Draw);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(A, Battlefield, "Test Parade");
    sc.counters(id, CounterKind::LORE, 2);
    sc.card(A, Battlefield, "Test Fox");
    sc.cards(
        A,
        Hand,
        &[
            "Test Small Bird",
            "Test Large Bird",
            "Test Sculpt",
            "Test Carve",
        ],
    );
    sc.card(B, Hand, "Test Carve");
    sc
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token && chars(&s.st, id).controller == A)
        .collect()
}
fn final_chapter(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert_eq!(s.st.stack.len(), 1);
}
fn options(s: &Script, ids: &[ObjectId]) {
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(
        s.options(),
        ids.iter()
            .map(|&id| OptionDesc::Card { card: id })
            .collect::<Vec<_>>()
    );
}
fn choose(s: &mut Script, id: ObjectId) {
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn see_all_matching_objects_then_exclude_the_whole_chosen_name() {
    let mut s = Script::new(scene().build());
    let id = s.find(A, Battlefield, "Test Parade").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("different names") && text.contains("artifact") && text.contains("creature"),
        "{text}"
    );
    for spell in ["Test Small Bird", "Test Large Bird", "Test Sculpt"] {
        s.cast(spell).pass_all();
    }
    s.pass().cast("Test Carve").pass_all();
    final_chapter(&mut s);
    s.cast("Test Carve").pass_all();
    let ids = tokens(&s);
    assert_eq!(ids.len(), 4);
    s.pass_all();
    options(&s, &ids);
    choose(&mut s, ids[1]);
    options(&s, &ids[2..]);
    assert_eq!(tokens(&s), ids);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, ids[2]);
        options(g, &ids[3..]);
        choose(g, ids[3]);
        let now = tokens(g);
        assert_eq!(now.len(), 7);
        let copies = &now[4..];
        let bird = copies
            .iter()
            .find(|&&id| chars(&g.st, id).name == "Test Bird")
            .unwrap();
        assert_eq!(chars(&g.st, *bird).power, Some(3));
        assert!(g.find(A, Graveyard, "Test Parade").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn can_stop_before_or_after_the_first_model_and_apply_token_replacements() {
    for one in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Twins");
        let mut s = Script::new(sc.build());
        s.cast("Test Sculpt")
            .pass_all()
            .cast("Test Carve")
            .pass_all();
        let ids = tokens(&s);
        assert_eq!(ids.len(), 4);
        final_chapter(&mut s);
        s.pass_all();
        options(&s, &ids);
        if one {
            choose(&mut s, ids[0]);
            options(&s, &ids[2..]);
        }
        s.respond(Response::Pick(vec![]));
        assert_eq!(tokens(&s).len(), if one { 6 } else { 4 });
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn no_tokens_skips_the_prompt_and_a_single_token_is_optional() {
    for one in [true, false] {
        let mut s = Script::new(scene().build());
        if one {
            s.cast("Test Carve").pass_all();
        }
        final_chapter(&mut s);
        s.pass_all();
        if one {
            options(&s, &tokens(&s));
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Graveyard, "Test Parade").is_some());
        assert_eq!(tokens(&s).len(), usize::from(one));
    }
}
#[test]
fn reject_other_counts_scopes_and_name_rules() {
    assert!(forge_test_blockers_with_tokens(SAGA, &TOKENS).is_empty());
    for bad in [
        SAGA.replace("WithDifferentNames$ True", "WithDifferentNames$ False"),
        SAGA.replace(
            "WithDifferentNames$ True",
            "WithDifferentNames$ True | NumCopies$ 2",
        ),
        SAGA.replace(".token+YouCtrl", ".token+OppCtrl"),
        SAGA.replace(".token+YouCtrl", ".YouCtrl"),
    ] {
        assert!(
            !forge_test_blockers_with_tokens(&bad, &TOKENS).is_empty(),
            "{bad}"
        );
    }
}
