//! D-2372. See docs/rules-notes/d2372-paid-graveyard-cast.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Test Mud Scout";
const SCOUT:&str="Name:Test Mud Scout
ManaCost:1 U
Types:Creature Human
PT:2/2
S:Mode$ ReduceCost | ValidCard$ Card.!wasCastFromYourHand | Activator$ You | Type$ Spell | Amount$ 1 | Description$ Text.
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Reuse | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Reuse:DB$ Play | ValidZone$ Graveyard | Valid$ Card.YouOwn | ValidSA$ Spell.Artifact,Spell.Instant,Spell.Sorcery | Controller$ You | Optional$ True | ReplaceGraveyard$ Exile | ReplaceGraveyardValid$ Instant,Sorcery
Oracle:Text.";
const CROWN: &str = "Name:Test Mud Crown\nManaCost:1\nTypes:Artifact\nOracle:";
const FROG: &str = "Name:Test Mud Frog\nManaCost:0\nTypes:Creature Frog\nPT:1/2\nOracle:";
const HEAL: &str = "Name:Test Mud Feast\nManaCost:1 U\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Mud Wall\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const QUEST: &str = "Name:Test Mud Bird
ManaCost:1
Types:Creature Bird
PT:2/1
AlternateMode:Adventure
Oracle:

ALTERNATE

Name:Test Mud Flight
ManaCost:1 U
Types:Instant Adventure
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCOUT, CROWN, FROG, HEAL, STOP, QUEST], &[]),
        2372,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, SOURCE);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc
}
fn attack(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s
}
fn cast(s: &mut Script, name: &str) {
    s.pick(
        "cast from graveyard",
        |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==name),
    )
    .pay();
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn pay_colored_mana_after_generic_reduction_and_leave_other_graveyards_alone() {
    let mut sc = scene();
    let blue = sc.card(A, Battlefield, "Island");
    sc.cards(A, Graveyard, &["Test Mud Feast", "Test Mud Frog", "Forest"]);
    sc.card(B, Graveyard, "Test Mud Crown");
    let mut s = attack(sc);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, SOURCE).unwrap())).join(" ");
    assert!(
        text.contains("artifact")
            && text.contains("instant")
            && text.contains("sorcery")
            && !text.contains("without paying"),
        "{text}"
    );
    assert_eq!(s.options().len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        cast(g, "Test Mud Feast");
        assert_eq!(chars(&g.st, g.st.stack[0].id).mana_value(), 2);
        assert!(g.st.object(blue).tapped);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
        assert!(g.find(A, Exile, "Test Mud Feast").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn decline_one_cast_or_resolve_an_artifact_while_the_colored_spell_is_unaffordable() {
    for decline in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Forest");
        let id = sc.card(A, Graveyard, "Test Mud Crown");
        sc.card(A, Graveyard, "Test Mud Feast");
        let mut s = attack(sc);
        assert_eq!(s.options(), &[OptionDesc::Card { card: id }]);
        if decline {
            s.respond(Response::Pick(vec![]));
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.object(id).zone, Graveyard);
        } else {
            cast(&mut s, "Test Mud Crown");
            s.pass_all();
            assert!(s.find(A, Battlefield, "Test Mud Crown").is_some());
        }
    }
}

#[test]
fn the_countered_artifact_goes_to_the_graveyard_and_a_countered_adventure_to_exile() {
    for artifact in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Island");
        sc.card(B, Hand, "Test Mud Wall");
        let name = if artifact {
            "Test Mud Crown"
        } else {
            "Test Mud Bird"
        };
        sc.card(A, Graveyard, name);
        let mut s = attack(sc);
        if artifact {
            cast(&mut s, name);
        } else {
            s.cast_face("Test Mud Flight").pay();
        }
        s.pass()
            .cast("Test Mud Wall")
            .target(if artifact { name } else { "Test Mud Flight" })
            .pay()
            .pass_all();
        assert!(s.st.stack.is_empty());
        let id = s
            .find(A, if artifact { Graveyard } else { Exile }, name)
            .unwrap();
        assert!(s.st.object(id).adventure.is_none());
    }
}

#[test]
fn an_adventure_cast_from_the_graveyard_offers_both_replacements() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Island");
    sc.card(A, Graveyard, "Test Mud Bird");
    let mut s = attack(sc);
    assert_eq!(s.options().len(), 1);
    s.cast_face("Test Mud Flight").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    let mut other = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pick("adventure", |_, o| {
        matches!(o, OptionDesc::ResolveAdventure { .. })
    });
    other.pick("exile", |_, o| matches!(o, OptionDesc::Lasting { .. }));
    for (g, permission) in [(&s, Some(A)), (&other, None)] {
        let id = g.find(A, Exile, "Test Mud Bird").unwrap();
        assert_eq!(g.st.object(id).adventure, permission);
        assert_eq!(g.st.player(A).life, 41);
    }
}

#[test]
fn fail_closed_for_different_price_owner_filter_or_replacement() {
    for bad in [
        SCOUT.replace("Card.YouOwn", "Card.OppOwn"),
        SCOUT.replace("ValidSA$ Spell.Artifact,Spell.Instant,Spell.Sorcery | ", ""),
        SCOUT.replace("Spell.Artifact,Spell.Instant,Spell.Sorcery", "Spell"),
        SCOUT.replace("Spell.Artifact", "Spell.Artifact+cmcLE3"),
        SCOUT.replace(
            "ReplaceGraveyardValid$ Instant,Sorcery",
            "ReplaceGraveyardValid$ Artifact",
        ),
        SCOUT.replace("Optional$ True", "Optional$ True | WithoutManaCost$ True"),
        SCOUT.replace("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
