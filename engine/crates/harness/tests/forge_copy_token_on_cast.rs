//! D-1661. Choose a token to copy when a delayed cast trigger resolves.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STORY: &str = "Name:Test Echo Tale\nManaCost:0\nTypes:Enchantment Saga\n\
 K:Chapter:1:Listen\n\
 SVar:Listen:DB$ Effect | Triggers$ Tune | SpellDescription$ Text.\n\
 SVar:Tune:Mode$ SpellCast | ValidActivatingPlayer$ You | ValidCard$ Card.nonCreature | TriggerZones$ Command | Execute$ Echo | TriggerDescription$ Text.\n\
 SVar:Echo:DB$ CopyPermanent | Choices$ Card.token+nonSaga+YouCtrl | ChoiceTitle$ Pick a model\nOracle:I — Text.";
const MAKER: &str = "Name:Test Workshop\nManaCost:2\nTypes:Instant\n\
 A:SP$ Token | TokenScript$ test_bell | SubAbility$ Next | SpellDescription$ Text.\n\
 SVar:Next:DB$ Token | TokenScript$ test_finch\nOracle:Text.";
const BELL: &str = "Name:Test Chime\nManaCost:no cost\nTypes:Artifact\nOracle:";
const FINCH: &str =
    "Name:Test Finch\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nK:Shroud\nOracle:Shroud";
const MIRROR: &str = "Name:Test Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Enchantment.YouCtrl | SpellDescription$ Text.\nOracle:Create a token that's a copy of target enchantment you control.";
const SONG: &str = "Name:Test Song\nManaCost:1\nTypes:Enchantment Saga\nK:Chapter:2:Gift,Gift\nSVar:Gift:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str =
    "Name:Test Echo Gift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const BEAR: &str = "Name:Test Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[STORY, MAKER, GIFT, BEAR, MIRROR, SONG],
            &[("test_bell", BELL), ("test_finch", FINCH)],
        ),
        1661,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Echo Tale",
            "Test Echo Gift",
            "Test Echo Gift",
            "Test Bear",
        ],
    );
    sc.card(A, Battlefield, "Test Song");
    sc.card(A, Hand, "Test Mirror");
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Battlefield, "test_finch");
    sc
}
fn begin(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Echo Tale").unwrap())).join(" ");
    assert!(text.contains("non-Saga token you control"), "{text}");
    let song = s.find(A, Battlefield, "Test Song").unwrap();
    s.cast("Test Mirror")
        .target_object(song)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    s.cast("Test Echo Tale").pass_all().pass_all();
    assert!(s.find(A, Graveyard, "Test Echo Tale").is_some());
    s.cast("Test Bear");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    s
}

#[test]
fn choose_a_shrouded_creature_then_an_artifact_after_the_source_is_gone() {
    let mut sc = scene();
    let bell = sc.card(A, Battlefield, "test_bell");
    let finch = sc.card(A, Battlefield, "test_finch");
    let mut s = begin(sc);
    s.cast("Test Echo Gift");
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("bird", |_, o| *o == OptionDesc::Card { card: finch })
            .pass_all();
        g.cast("Test Echo Gift").pass_all();
        assert_eq!(g.options().len(), 3);
        g.pick("artifact", |_, o| *o == OptionDesc::Card { card: bell })
            .pass_all();
        assert_eq!(g.st.player(A).life, 44);
        for name in ["Test Finch", "Test Chime"] {
            assert_eq!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| g.name(id) == name && g.st.object(id).controller == A)
                    .count(),
                2
            );
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn no_eligible_model_still_triggers_and_creates_nothing() {
    let mut s = begin(scene());
    let before = s.st.zones.battlefield.clone();
    s.cast("Test Echo Gift");
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.battlefield, before);
}

#[test]
fn reject_other_choices_or_copy_modifications() {
    for bad in [
        STORY.replace("nonSaga", "Saga"),
        STORY.replace("YouCtrl", "OppCtrl"),
        STORY.replace("DB$ CopyPermanent", "DB$ CopyPermanent | NumCopies$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
