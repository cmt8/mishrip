//! D-2316. CR 107.3, 113.7a, 702.141a. See docs/rules-notes/d2316-granted-encore.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HOST: &str = "Test Echo Keeper";
const GRANT:&str="Name:Test Echo Keeper
ManaCost:4 R
Types:Legendary Creature Wizard
PT:5/6
K:Encore:5
S:Mode$ IgnoreLegendRule | ValidCard$ Wizard.YouCtrl | Description$ Text.
S:Mode$ Continuous | EffectZone$ Battlefield | AffectedZone$ Graveyard | Affected$ Wizard.Creature+YouCtrl | AddKeyword$ Encore:X:XAlternative$ Number$ConvertedManaCost | Description$ Text.
Oracle:Each Wizard creature card in your graveyard has encore {X}, where X is its mana value.";
const PET: &str = "Test Echo Mage";
const WIZ: &str = "Name:Test Echo Mage\nManaCost:X 1 U\nTypes:Creature Human Wizard\nPT:2/1\nK:Flying\nOracle:Text.";
const BEAST: &str = "Name:Test Echo Ox\nManaCost:U\nTypes:Creature Ox\nPT:1/2\nOracle:";
const KILL: &str = "Name:Test Echo Fade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FLIP: &str = "Name:Test Echo Mage\nManaCost:1 U\nTypes:Creature Human Wizard\nPT:2/1\nA:AB$ SetState | Defined$ Self | Cost$ 0 | Mode$ Transform | SpellDescription$ Text.\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Echo Hawk\nManaCost:no cost\nTypes:Creature Bird\nPT:3/2\nK:Flying\nOracle:";
fn scene(mana: usize, mage: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GRANT, mage, BEAST, KILL], &[]),
        2316,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    for _ in 0..mana {
        sc.card(A, Battlefield, "Forest");
    }
    sc.card(A, Battlefield, HOST);
    sc.card(A, Hand, "Test Echo Fade");
    sc.card(A, Graveyard, PET);
    sc
}
fn tokens(g: &Script) -> Vec<ObjectId> {
    g.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| g.st.object(id).is_token)
        .collect()
}
#[test]
fn only_the_receivers_mana_value_and_sorcery_window_allow_activation() {
    for (mana, step, ok) in [
        (1, Step::PrecombatMain, false),
        (2, Step::BeginningOfCombat, false),
        (2, Step::PrecombatMain, true),
    ] {
        let mut sc = scene(mana, WIZ);
        sc.turn(A, step);
        let wrong = sc.card(A, Graveyard, "Test Echo Ox");
        let foe = sc.card(B, Graveyard, PET);
        let s = Script::new(sc.build());
        let host = s.find(A, Battlefield, HOST).unwrap();
        let id = s.find(A, Graveyard, PET).unwrap();
        let text = rules_text(s.st.card_def(host)).join(" ");
        assert!(
            text.contains("Encore {5}")
                && text.to_lowercase().contains("encore {x}")
                && text.contains("mana value"),
            "{text}"
        );
        for obj in [wrong, foe, id] {
            assert_eq!(
                chars(&s.st, obj).abilities.iter().any(|a| a.granted),
                obj == id
            );
            assert_eq!(
                s.has(|_, o| matches!(o,OptionDesc::ActivateAbility {source,..}if *source==obj)),
                ok && obj == id
            );
        }
    }
}
#[test]
fn losing_the_grant_does_not_change_which_card_is_copied() {
    let mut s = Script::new(scene(3, WIZ).build());
    let host = s.find(A, Battlefield, HOST).unwrap();
    s.activate(PET);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        assert_eq!(g.st.stack[0].x, 2);
        assert!(g.find(A, Exile, PET).is_some());
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.st.object(id).tapped)
                .count(),
            2
        );
        g.cast("Test Echo Fade")
            .target_object(host)
            .pass_all()
            .pass_all();
        let ids = tokens(g);
        assert_eq!(ids.len(), 2);
        for &id in &ids {
            let c = chars(&g.st, id);
            assert_eq!(c.name, PET);
            assert!(c.has(Keyword::Flying) && c.has(Keyword::Haste));
            assert_eq!(c.power, Some(2));
        }
        assert_eq!(player_view(&g.st, B).delayed[0].objects, ids);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_legend_exception_ends_when_the_grantor_leaves() {
    let mut s = Script::new(
        scene(
            0,
            &WIZ.replace("X 1 U", "0")
                .replace("Types:Creature", "Types:Legendary Creature"),
        )
        .build(),
    );
    let host = s.find(A, Battlefield, HOST).unwrap();
    s.activate(PET).pay().pass_all();
    assert_eq!(tokens(&s).len(), 2);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.cast("Test Echo Fade").target_object(host).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::LegendRule, A));
}
#[test]
fn double_faced_cards_make_double_faced_tokens() {
    let mut s = Script::new(scene(2, FLIP).build());
    s.activate(PET).pay().pass_all();
    let ids = tokens(&s);
    assert_eq!(ids.len(), 2);
    s.activate(PET).pass_all();
    assert_eq!(
        ids.iter()
            .filter(|&&id| chars(&s.st, id).name == "Test Echo Hawk")
            .count(),
        1
    );
}
#[test]
fn keep_incomplete_or_unpriced_grants_blocked() {
    for bad in [
        GRANT.replace("Wizard.Creature+YouCtrl", "Wizard.YouCtrl"),
        GRANT.replace("Wizard.Creature+YouCtrl", "Wizard.Creature+OppCtrl"),
        GRANT.replace("AffectedZone$ Graveyard", "AffectedZone$ Hand"),
        GRANT.replace("Number$ConvertedManaCost", "Number$Power"),
        GRANT.replace("its mana value", "your life total"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
