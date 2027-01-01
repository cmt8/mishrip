//! D-2168. See docs/rules-notes/d2168-legendary-ability-sources.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const GLASS: &str = "Name:Test Noble Glass\nManaCost:0\nTypes:Legendary Artifact\n\
A:AB$ CopySpellAbility | Cost$ T | TargetType$ Activated.YouCtrl,Triggered.YouCtrl | ValidTgts$ Card.Legendary+Other+!IsCommander | MayChooseTarget$ True | SpellDescription$ Text.\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Copy target ability you control from another legendary source that's not a commander. You may choose new targets for the copy.";
const CAT: &str = "Name:Test Noble Cat\nManaCost:0\nTypes:Legendary Creature Cat\nPT:2/2\n\
A:AB$ GainLife | Cost$ 0 | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Noble Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\n\
A:AB$ GainLife | Cost$ 0 | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BOOK: &str =
    "Name:Test Noble Book\nManaCost:2\nTypes:Legendary Artifact\nK:Cycling:1\nOracle:Cycling {1}";
const SHRINE: &str = "Name:Test Noble Shrine\nManaCost:0\nTypes:Legendary Enchantment\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GLASS, CAT, FOX, BOOK, SHRINE], &[]),
        2168,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Island");
    sc
}
fn can_copy(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source == id))
}
fn copy(s: &mut Script) {
    let id = s.st.stack.last().unwrap().id;
    s.activate("Test Noble Glass")
        .target_object(id)
        .pass_all()
        .pass_all()
        .pass_all();
}
#[test]
fn cr_903_3_the_ability_must_be_yours_and_the_source_legendary_but_not_a_commander() {
    for (player, name, commander, legal) in [
        (A, "Test Noble Cat", false, true),
        (B, "Test Noble Cat", false, false),
        (A, "Test Noble Cat", true, false),
        (A, "Test Noble Fox", false, false),
    ] {
        let mut sc = scene();
        if commander {
            sc.commander(player, Battlefield, name);
        } else {
            sc.card(player, Battlefield, name);
        }
        let glass = sc.card(A, Battlefield, "Test Noble Glass");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(glass)).join(" ");
        assert!(
            words.contains("another legendary source") && words.contains("commander"),
            "{words}"
        );
        if player == B {
            s.pass();
        }
        s.activate(name).pay();
        if player == B {
            s.pass();
        }
        assert_eq!(can_copy(&s, glass), legal, "{name} {player:?} {commander}");
        if legal {
            copy(&mut s);
            assert_eq!(s.st.player(A).life, 44);
        }
    }
}
#[test]
fn cr_113_7_the_same_source_is_excluded_even_for_a_different_trigger() {
    for same in [true, false] {
        let mut sc = scene();
        if !same {
            sc.card(A, Battlefield, "Test Noble Glass");
        }
        let name = if same {
            "Test Noble Glass"
        } else {
            "Test Noble Shrine"
        };
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        s.cast(name).pay().pass_all();
        let glass = s.find(A, Battlefield, "Test Noble Glass").unwrap();
        assert_eq!(can_copy(&s, glass), !same);
        if !same {
            copy(&mut s);
            assert_eq!(s.st.player(A).life, 44);
        }
    }
}
#[test]
fn cr_608_2h_legendary_cycling_source_uses_last_known_information() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Noble Glass");
    sc.card(A, Hand, "Test Noble Book");
    let mut s = Script::new(sc.build());
    s.activate("Test Noble Book").pay();
    assert!(s.find(A, Graveyard, "Test Noble Book").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        copy(g);
        assert_eq!(g.st.zones.hands[A.index()].len(), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn reject_unrecognized_ability_sources_and_mixed_controllers() {
    for bad in [
        GLASS.replace("+!IsCommander", "+Mystery"),
        GLASS.replace("Triggered.YouCtrl", "Triggered"),
        GLASS.replace("Legendary+Other", "Legendary+Other+Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
