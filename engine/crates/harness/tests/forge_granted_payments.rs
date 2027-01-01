//! D-415. See docs/rules-notes/d415-granted-payments.md.
use card_model::Keyword;
use engine_core::mana::ManaType::{self, Blue, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PILLAR: &str = "Name:Test Millstone Tower\nManaCost:3\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Card.nonArtifact+YouCtrl+wasCast | AffectedZone$ Stack | AddKeyword$ Improvise | Description$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Bell\nManaCost:1\nTypes:Artifact\nOracle:";
const MILL: &str = "Test Millstone Tower";
const SEED: &str = "Name:Test Green Seed\nManaCost:1 G\nTypes:Creature Plant\nPT:1/1\nOracle:";
const CUB: &str = "Name:Test Cub\nManaCost:G\nTypes:Creature Bear\nPT:1/1\nOracle:";
const BLOCK: &str = "Name:Test Shield\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const SONG: &str = "Name:Test Song\nManaCost:2 U\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn setup(grant: &str, extra: &[&str]) -> Scenario {
    let mut cards = vec![grant, BELL, SEED, CUB, BLOCK, SONG];
    cards.extend(extra);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        415,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 14);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn tap(s: &mut Script, id: ObjectId, mana: Option<ManaType>) {
    s.pick("direct payment", |_, o| {
        *o == OptionDesc::TapToPay { source: id, mana }
    });
}
#[test]
fn cr_702_126a_project_the_spell_and_reserve_its_colored_mana_first() {
    let mut sc = setup(PILLAR, &[]);
    let grant = sc.card(A, Battlefield, MILL);
    let stone = sc.card(A, Battlefield, "Test Bell");
    let shield = sc.card(A, Battlefield, "Test Shield");
    sc.cards(A, Hand, &["Test Song", "Test Bell", "Test Cub"]);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(grant)).join(" ");
    assert!(
        text.contains("Nonartifact spells you cast have improvise"),
        "{text}"
    );
    assert!(!s.can_cast("Test Cub"));
    s.cast("Test Song");
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o,OptionDesc::TapForMana{source,..}if *source==shield))
    );
    s.tap("Test Shield", Blue);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TapToPay{source,..}if *source==shield)));
    assert!(player_view(&s.st, B).decision.is_none());
    tap(&mut s, stone, None);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        tap(g, grant, None);
        let spell = g.st.stack[0].id;
        assert!(engine_core::layers::chars(&g.st, spell).has(Keyword::Improvise));
        assert_eq!(g.st.object(spell).spent_to_cast.total(), 1);
        g.pass_all();
        assert!(g.st.object(grant).tapped && g.st.object(stone).tapped);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_702_126c_only_the_qualifying_spells_of_that_controller() {
    let mut sc = setup(PILLAR, &[]);
    sc.card(A, Battlefield, MILL);
    sc.card(A, Hand, "Test Bell");
    sc.cards(B, Battlefield, &["Test Bell", "Test Bell", "Island"]);
    sc.card(B, Hand, "Test Song");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Bell"));
    s.pass();
    assert!(!s.can_cast("Test Song"));
}
#[test]
fn cr_702_51d_multiple_grants_still_pay_once_per_creature() {
    let grant = PILLAR
        .replace("nonArtifact", "Creature")
        .replace("Improvise", "Convoke");
    let mut sc = setup(&grant, &[]);
    sc.cards(A, Battlefield, &[MILL, MILL]);
    let cub = sc.card(A, Battlefield, "Test Cub");
    sc.sick(cub);
    sc.cards(A, Hand, &["Test Green Seed", "Test Cub"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Green Seed"));
    s.cast("Test Cub");
    assert_eq!(s.options().len(), 1);
    tap(&mut s, cub, Some(Green));
    s.pass_all();
    assert!(s.st.object(cub).tapped);
}
#[test]
fn cr_601_2g_sacrificing_the_grant_to_make_mana_removes_the_payment_method() {
    let grant = PILLAR.replace("Types:Artifact", "Types:Creature Spirit\nPT:2/2");
    let grove = "Name:Test Grove\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T Sac<1/Creature> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
    for other in [false, true] {
        let mut sc = setup(&grant, &[grove]);
        let source = sc.card(A, Battlefield, MILL);
        sc.cards(A, Battlefield, &["Test Grove", "Test Bell"]);
        sc.card(A, Hand, "Test Green Seed");
        if other {
            sc.card(A, Battlefield, "Test Cub");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Green Seed"), other);
        if other {
            s.cast("Test Green Seed").tap("Test Grove", Green);
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            assert_eq!(s.options().len(), 1);
            s.respond(Response::Pick(vec![0])).pay().pass_all();
            assert!(s.find(A, Graveyard, "Test Cub").is_some());
            assert!(s.st.still_there(source));
        }
    }
}
#[test]
fn cr_601_2a_from_a_graveyard_needs_the_actual_graveyard_permission() {
    let grant = PILLAR.replace("wasCast", "wasCastFromGraveyard");
    let door = "Name:Test Door\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouOwn | MayPlay$ True | AffectedZone$ Graveyard | Description$ Text.\nOracle:Text.";
    let mut sc = setup(&grant, &[door]);
    sc.cards(A, Battlefield, &[MILL, "Forest", "Test Door"]);
    let first = sc.card(A, Graveyard, "Test Green Seed");
    let second = sc.card(A, Hand, "Test Green Seed");
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| *o == OptionDesc::CastSpell { card: second }));
    s.pick("graveyard cast", |_, o| {
        *o == OptionDesc::CastSpell { card: first }
    })
    .pay()
    .pass_all();
    assert!(s.find(A, Battlefield, "Test Green Seed").is_some());
}
#[test]
fn reject_other_zones_conditions_or_payments() {
    for bad in [
        PILLAR.replace("Stack", "Hand"),
        PILLAR.replace("YouCtrl", "OppCtrl"),
        PILLAR.replace("wasCast", "wasCastThisTurn"),
        PILLAR.replace("Improvise", "Improvise | Condition$ PlayerTurn"),
        PILLAR.replace("Improvise", "Improvise | RemoveAllAbilities$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
