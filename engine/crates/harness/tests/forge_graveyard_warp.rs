//! D-1434. See docs/rules-notes/d1434-graveyard-warp.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Late Mole";
const MOLE: &str = r#"Name:Test Late Mole
ManaCost:2 G
Types:Creature Mole
PT:2/4
S:Mode$ Continuous | Affected$ Card.Self | MayPlay$ True | ValidSA$ Spell.Warp | AffectedZone$ Graveyard | EffectZone$ Graveyard | Description$ Text.
K:Warp:G PayLife<3>
Oracle:Text."#;
const BIRD: &str =
    "Name:Test Early Bird\nManaCost:G\nTypes:Creature Bird\nPT:1/2\nK:Warp:0\nOracle:Text.";
const GATE: &str = "Name:Test Late Gate\nManaCost:2\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Creature.YouOwn+nonLand | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | MayPlayText$ Creature | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[MOLE, BIRD, GATE], &[]),
        1434,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc
}
fn step(s: &mut Script, step: Step) {
    for _ in 0..80 {
        if s.st.turn.step == step && s.st.turn.active == A && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missed {step:?}");
}
#[test]
fn graveyard_price_creates_the_usual_delayed_permission_only_after_exile() {
    let mut sc = scene();
    let id = sc.card(A, Graveyard, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("from your graveyard using its warp ability") && text.contains("Pay 3 life"),
        "{text}"
    );
    assert!(!s.can_cast(NAME) && s.can_cast_with(NAME));
    s.cast_with(NAME).pay();
    let spell = s.st.stack[0].id;
    assert_eq!(s.st.object(spell).arrived.cast.unwrap().from, Graveyard);
    assert_eq!(s.st.player(A).life, 17);
    s.pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        step(g, Step::End);
        g.pass_all();
        assert!(g.find(A, Exile, NAME).is_some());
        assert!(!g.can_cast(NAME) && !g.can_cast_with(NAME));
        step(g, Step::PrecombatMain);
        assert!(g.can_cast(NAME) && !g.can_cast_with(NAME));
        g.cast(NAME).pay().pass_all();
        assert!(g.st.delayed.is_empty());
        assert_eq!(g.st.player(A).life, 17);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn an_independent_allowance_neither_grants_warp_nor_gets_spent_by_it() {
    for warp in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Late Gate");
        let first = sc.card(A, Graveyard, NAME);
        let other = sc.card(A, Graveyard, "Test Early Bird");
        let mut s = Script::new(sc.build());
        assert!(s.can_cast_with(NAME) && !s.can_cast_with("Test Early Bird"));
        if warp {
            s.cast_with(NAME);
        } else {
            s.pick(
                "ordinary grant",
                |_, o| matches!(o,OptionDesc::GraveyardPlay{card,..} if *card==first),
            );
        }
        s.pay().pass_all();
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::GraveyardPlay{card,..}if *card==other)),
            warp
        );
        assert_eq!(s.st.delayed.len(), usize::from(warp));
        assert_eq!(s.st.player(A).life, if warp { 17 } else { 20 });
    }
}
#[test]
fn respect_owner_timing_and_life_even_with_enough_mana() {
    for (who, step, life) in [
        (B, Step::PrecombatMain, 20),
        (A, Step::Upkeep, 20),
        (A, Step::PrecombatMain, 2),
    ] {
        let mut sc = scene();
        sc.turn(A, step);
        sc.life(A, life);
        sc.card(who, Graveyard, NAME);
        let s = Script::new(sc.build());
        assert!(!s.can_cast_with(NAME) && !s.can_cast(NAME));
    }
}
#[test]
fn require_the_linked_ability_and_zones() {
    for bad in [
        MOLE.replace("K:Warp:G PayLife<3>\n", ""),
        MOLE.replace("Spell.Warp", "Spell.Other"),
        MOLE.replace("EffectZone$ Graveyard", "EffectZone$ Hand"),
        MOLE.replace("Graveyard", "Exile"),
        MOLE.replace("MayPlay$ True", "MayPlay$ True | RaiseCost$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
