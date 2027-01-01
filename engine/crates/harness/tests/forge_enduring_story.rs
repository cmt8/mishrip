//! Count storied permanents once and apply their effects before checking entry triggers.

use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, layers::chars, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Name:Test Brass Singer
ManaCost:0
Types:Legendary Artifact Creature Construct
PT:1/1
K:Storied
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ 2 | AddToughness$ 2 | Condition$ EnduringStory | Description$ Text.
Oracle:Text.";
const ARMORY:&str = "Name:Test Wooden Workshop
ManaCost:0
Types:Enchantment
S:Mode$ AlternativeCost | ValidSA$ Activated.Equip | ValidPlayer$ You | Cost$ 0 | CheckSVar$ N | SVarCompare$ EQ0 | Condition$ EnduringStory | Description$ Text.
SVar:N:Count$ThisTurnActivated_Activated.Equip+YouCtrl
Oracle:Text.";
const CAP: &str =
    "Name:Test Woven Cap\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:PayLife<1>\nOracle:Text.";
const TALE: &str = "Name:Test Woven Tale\nManaCost:1\nTypes:Enchantment Saga\n\
K:Chapter:2:Tale,Tale\nSVar:Tale:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WATCH:&str="Name:Test Quiet Watch
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+powerGE3 | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.
SVar:Gain:DB$ GainLife | LifeAmount$ 5
Oracle:Text.";
const FALL: &str = "Name:Test Brass Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SINGER: &str = "Test Brass Singer";
const WORKSHOP: &str = "Test Wooden Workshop";
const HELM: &str = "Test Woven Cap";
const STORY: &str = "Test Woven Tale";
const BELL: &str = "Test Quiet Watch";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, ARMORY, CAP, TALE, WATCH, FALL], &[]),
        1708,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn free(s: &Script) -> bool {
    s.options()
        .iter()
        .any(|o| matches!(o, OptionDesc::EquipForZero { .. }))
}
#[test]
fn cr_702_195a_count_permanents_once_and_check_the_right_controller() {
    for prior in [false, true] {
        let mut sc = scene();
        let singer = sc.card(A, Battlefield, SINGER);
        sc.cards(A, Battlefield, &[HELM, WORKSHOP, "Forest"]);
        sc.cards(B, Battlefield, &[HELM, STORY, BELL]);
        sc.card(A, Hand, BELL);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(singer)).join(" ");
        assert!(
            text.contains("Storied") && text.contains("an enduring story"),
            "{text}"
        );
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, WORKSHOP).unwrap())).join(" ");
        assert!(text.contains("an enduring story"), "{text}");
        assert!(!s.st.player(A).enduring_story && !s.st.player(B).enduring_story);
        assert!(!free(&s));
        if prior {
            s.activate(HELM).target(SINGER).pass_all();
        }
        s.cast(BELL).pay().pass_all();
        assert!(s.st.player(A).enduring_story && !s.st.player(B).enduring_story);
        assert_eq!(free(&s), !prior);
        if !prior {
            s.pick("zero", |_, o| matches!(o, OptionDesc::EquipForZero { .. }))
                .target(SINGER)
                .pass_all();
            assert!(!free(&s));
        }
        assert_eq!(s.st.player(A).life, if prior { 39 } else { 40 });
    }
}
#[test]
fn cr_702_195c_reapply_effects_before_entry_triggers() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &[BELL, STORY]);
    sc.card(A, Hand, SINGER);
    let mut s = Script::new(sc.build());
    s.cast(SINGER).pay().pass_all();
    let id = s.find(A, Battlefield, SINGER).unwrap();
    assert_eq!(chars(&s.st, id).power, Some(3));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 45);
}
#[test]
fn cr_702_195b_designations_survive_departure_and_reload_independently() {
    let mut sc = scene();
    for p in [A, B] {
        sc.cards(p, Battlefield, &[SINGER, STORY, HELM]);
    }
    sc.card(A, Hand, "Test Brass Fall");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, SINGER).unwrap();
    s.cast("Test Brass Fall").target_object(id).pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::GotEnduringStory { .. })), 2);
    let loaded = load_json(&save_json(&s.st)).unwrap();
    for p in [A, B] {
        assert!(loaded.player(p).enduring_story);
        assert!(player_view(&loaded, B).players[p.index()].enduring_story);
        assert!(!loaded.player(p).citys_blessing);
    }
    assert_eq!(loaded.state_hash(), s.st.state_hash());
}
#[test]
fn reject_unmodeled_qualifications() {
    for bad in [
        SOURCE.replace("Storied", "Storied:4"),
        FALL.replace("A:SP", "K:Storied\nA:SP"),
        SOURCE.replace("EnduringStory", "EnduringStoryExtra"),
        ARMORY.replace("EQ0", "GE0"),
        ARMORY.replace("YouCtrl", "OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_702_195a_ability_removal_prevents_the_story_and_only_the_conditional_followup() {
    let fog = "Name:Test Dense Hush\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";
    let spell="Name:Test Burning Chorus
ManaCost:0
Types:Sorcery
A:SP$ Discard | Mode$ Hand | Defined$ You | RememberDiscarded$ True | SubAbility$ Restore | SpellDescription$ Text.
SVar:Restore:DB$ Draw | NumCards$ N | SubAbility$ Flare
SVar:Flare:DB$ DealDamage | Defined$ Player.Opponent | NumDmg$ N | Condition$ EnduringStory | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
SVar:N:Remembered$Amount
Oracle:Text.";
    for blank in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[SOURCE, TALE, CAP, fog, spell], &[]),
            1708,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.library(A, "Forest", 10);
        sc.library(B, "Forest", 10);
        sc.cards(A, Battlefield, &[SINGER, HELM, STORY]);
        if blank {
            sc.card(A, Battlefield, "Test Dense Hush");
        }
        sc.cards(A, Hand, &["Test Burning Chorus", "Island", "Island"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Burning Chorus")
            .pay()
            .pass_all()
            .keep_graveyard_order();
        assert_eq!(s.st.player(A).enduring_story, !blank);
        assert_eq!(player_view(&s.st, B).players[A.index()].hand_size, 2);
        assert_eq!(s.st.player(B).life, if blank { 40 } else { 38 });
    }
}
// The multiplier can be independent of the grant.
const ECHO:&str="Name:Test Goblin Minstrel
ManaCost:0
Types:Legendary Creature Goblin
PT:2/2
S:Mode$ Panharmonicon | ValidCard$ Goblin.YouCtrl | Condition$ EnduringStory | Description$ Text.
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Welcome | TriggerDescription$ Text.
SVar:Welcome:DB$ GainLife | LifeAmount$ 2
Oracle:Text.";
const HUSH:&str="Name:Test Goblin Hush
ManaCost:0
Types:Creature Goblin
PT:1/1
S:Mode$ Continuous | Affected$ Creature.Construct | RemoveAllAbilities$ True | Description$ Text.
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Mourn | TriggerDescription$ Text.
SVar:Mourn:DB$ GainLife | LifeAmount$ 3
Oracle:Text.";
fn resolve_echo(s: &mut Script, count: usize) {
    if s.kind() == engine_core::ChoiceKind::OrderTriggers {
        s.respond(engine_core::Response::Order((0..count).collect()));
    }
    assert_eq!(s.st.stack.len(), count);
    for _ in 0..count {
        s.pass_all();
    }
}
#[test]
fn cr_603_2d_and_702_195c_a_third_historic_permanent_sees_its_own_multiplier() {
    for prior in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[ECHO, SOURCE, CAP], &[]),
            1709,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, "Test Goblin Minstrel");
        sc.card(A, Battlefield, SINGER);
        if prior {
            sc.card(A, Battlefield, HELM);
        }
        let mut s = Script::new(sc.build());
        assert!(!s.st.player(A).enduring_story);
        s.cast("Test Goblin Minstrel").pay().pass_all();
        let text =
            rules_text(s.st.card_def(s.find(A, Battlefield, "Test Goblin Minstrel").unwrap()))
                .join(" ");
        assert!(
            text.contains("As long as you have an enduring story"),
            "{text}"
        );
        assert_eq!(s.st.player(A).enduring_story, prior);
        resolve_echo(&mut s, if prior { 2 } else { 1 });
        assert_eq!(s.st.player(A).life, if prior { 44 } else { 42 });
    }
    assert!(!forge_test_blockers(&ECHO.replace("EnduringStory", "EnduringStoryExtra")).is_empty());
}
#[test]
fn cr_603_10a_a_departure_uses_the_controllers_earlier_designation() {
    for suppressed in [false, true] {
        let source = if suppressed {
            SOURCE.to_string()
        } else {
            SOURCE.replace("Construct", "Elf")
        };
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[ECHO, &source, CAP, HUSH, FALL], &[]),
            1709,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.cards(
            A,
            Battlefield,
            &["Test Goblin Minstrel", SINGER, HELM, "Test Goblin Hush"],
        );
        sc.card(A, Hand, "Test Brass Fall");
        let mut s = Script::new(sc.build());
        assert_eq!(s.st.player(A).enduring_story, !suppressed);
        s.cast("Test Brass Fall")
            .target("Test Goblin Hush")
            .pay()
            .pass_all();
        assert!(s.st.player(A).enduring_story);
        resolve_echo(&mut s, if suppressed { 1 } else { 2 });
        assert_eq!(s.st.player(A).life, if suppressed { 43 } else { 46 });
    }
}
