//! D-2369. See docs/rules-notes/d2369-turn-up-mana.md.
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, mana::ManaType,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Test Moss Druid";
const DRUID:&str="Name:Test Moss Druid
ManaCost:1 G
Types:Creature Elf Druid
PT:0/4
A:AB$ Mana | Cost$ T | Produced$ Any | SpellDescription$ Text.
A:AB$ Mana | Cost$ T | Produced$ Any | Amount$ 2 | RestrictValid$ Static.isTurnFaceUp | SpellDescription$ Text.
Oracle:Text.";
const FOX: &str =
    "Name:Test Moss Fox\nManaCost:1 U\nTypes:Creature Fox\nPT:3/1\nK:Morph:U U\nOracle:Text.";
const BEAR: &str =
    "Name:Test Moss Bear\nManaCost:1 U\nTypes:Creature Bear\nPT:3/1\nK:Disguise:U U\nOracle:Text.";
const EEL: &str = "Name:Test Moss Eel\nManaCost:U U\nTypes:Creature Fish\nPT:3/1\nOracle:";
const BAT: &str =
    "Name:Test Moss Bat\nManaCost:3\nTypes:Creature Bat\nPT:3/1\nK:Morph:U U B U\nOracle:Text.";
const FILTER: &str = "Name:Test Moss Ring\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ 1 T | Produced$ U B | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Moss Lake\nManaCost:U\nTypes:Artifact\nA:AB$ GainLife | Cost$ U | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

const DRUM: &str = "Name:Test Moss Drum
ManaCost:1
Types:Artifact
A:AB$ Mana | Cost$ T tapXType<1/Creature> | Produced$ Any | SpellDescription$ Text.
Oracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DRUID, FOX, BEAR, EEL, BAT, FILTER, OTHER, DRUM], &[]),
        2369,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc.card(A, Battlefield, SOURCE);
    sc
}
fn hidden(sc: &mut Scenario, name: &str, how: FaceDown) -> ObjectId {
    let id = sc.card(A, Battlefield, name);
    sc.st.objects.get_mut(&id).unwrap().face_down = Some(how);
    id
}
fn turn(s: &mut Script, id: ObjectId) {
    s.pick(
        "turn up",
        |_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object==id),
    );
}
fn two(s: &mut Script) {
    s.pick("restricted blue",|s,o|matches!(o,OptionDesc::TapForMana{source,mana:ManaType::Blue,ability:Some(_)} if s.name(*source)==SOURCE));
}

#[test]
fn direct_and_floating_mana_cover_all_four_methods() {
    for (how, name) in [
        (FaceDown::Morph, "Test Moss Fox"),
        (FaceDown::Disguise, "Test Moss Bear"),
        (FaceDown::Manifest, "Test Moss Eel"),
        (FaceDown::Cloak, "Test Moss Eel"),
    ] {
        for floating in [false, true] {
            let mut sc = scene();
            let id = hidden(&mut sc, name, how);
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(s.find(A, Battlefield, SOURCE).unwrap())).join(" ");
            assert!(text.contains("turn permanents face up"), "{text}");
            if floating {
                two(&mut s);
            }
            turn(&mut s, id);
            if !floating {
                assert_eq!(s.kind(), ChoiceKind::PayMana);
                two(&mut s);
            }
            s.pay();
            assert!(s.st.object(id).face_down.is_none());
            assert_eq!(chars(&s.st, id).power, Some(3));
            assert!(s.st.stack.is_empty());
        }
    }
}

#[test]
fn restricted_pool_excludes_spells_face_down_casts_and_activations() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Moss Lake");
    sc.cards(
        A,
        Hand,
        &["Test Moss Lake", "Test Moss Eel", "Test Moss Fox"],
    );
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Moss Lake"));
    assert!(!s.can_cast("Test Moss Eel"));
    two(&mut s);
    assert!(!s.can_cast("Test Moss Lake"));
    assert!(!s.can_cast("Test Moss Eel"));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    let mut sc = scene();
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Moss Fox");
    let mut s = Script::new(sc.build());
    two(&mut s);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::CastFaceDown { .. })));
}

#[test]
fn nested_filter_cost_needs_unrestricted_mana_and_preserves_outer_payment() {
    for land in [false, true] {
        let mut sc = scene();
        let id = hidden(&mut sc, "Test Moss Bat", FaceDown::Morph);
        let ring = sc.card(A, Battlefield, "Test Moss Ring");
        if land {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        two(&mut s);
        assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==ring)));
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::TurnFaceUp { .. })),
            land
        );
        if land {
            turn(&mut s, id);
            assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==ring)));
            s.tap("Forest", ManaType::Green);
            s.pick(
                "filter",
                |_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==ring),
            );
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut replay] {
                g.pay();
                assert!(g.st.object(id).face_down.is_none());
                assert!(g.st.object(ring).tapped);
            }
            assert_eq!(save_json(&s.st), save_json(&replay.st));
        }
    }
}

#[test]
fn nested_tap_keeps_the_restricted_source_available_after_loading() {
    let mut sc = scene();
    let id = hidden(&mut sc, "Test Moss Bat", FaceDown::Morph);
    sc.card(A, Battlefield, "Test Moss Drum");
    sc.card(A, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    turn(&mut s, id);
    s.tap("Test Moss Drum", ManaType::Black);
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    assert_eq!(s.options(), &[OptionDesc::Card { card: id }]);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("tap the face-down creature", |_, o| {
            *o == OptionDesc::Card { card: id }
        });
        two(g);
        g.pay();
        assert!(g.st.object(id).face_down.is_none());
        assert!(g.st.object(id).tapped);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn reject_other_static_and_mixed_negative_restrictions() {
    for other in [
        "Static",
        "Static.isCastFaceDown",
        "Static.isTurnFaceUp+inZoneBattlefield",
        "Static.isTurnFaceUp,CantCastNonArtifactSpells",
    ] {
        assert!(!forge_test_blockers(&DRUID.replace("Static.isTurnFaceUp", other)).is_empty());
    }
}
