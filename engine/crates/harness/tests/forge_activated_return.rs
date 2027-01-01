//! D-973. CR 400.7j. See docs/rules-notes/d973-activated-return.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::controller_of, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sun Lens";
const LENS: &str = "Name:Test Sun Lens\nManaCost:3\nTypes:Creature Wizard\nPT:1/3\n\
 A:AB$ ChangeZone | Cost$ 1 C | ValidTgts$ Creature.Other | TargetMin$ 1 | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | ForgetOtherTargets$ True | SubAbility$ Reset | SpellDescription$ Text.\n\
 SVar:Reset:DB$ ChangeZone | Origin$ Exile | Defined$ Remembered | Destination$ Battlefield | Tapped$ True\nOracle:Text.";
const BAT: &str = "Name:Test Sun Bat\nManaCost:1\nTypes:Creature Bat\nPT:1/1\nOracle:";
const STONE: &str = "Name:Test Sun Stone\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Sun Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Sun Scorch\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Test Sun Call\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_sun | SpellDescription$ Text.\nOracle:Text.";

fn scene(lens: &str, colorless: bool) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[lens, BAT, STONE, TAKE, REMOVE, TOKEN],
            &[(
                "test_sun",
                "Name:Test Sun Fox\nManaCost:no cost\nColors:white\nTypes:Creature Fox\nPT:1/1\nOracle:",
            )],
        ),
        973,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(A, Battlefield, &["Forest"; 3]);
    if colorless {
        sc.cards(A, Battlefield, &["Test Sun Stone"; 2]);
    }
    sc.cards(
        A,
        Hand,
        &["Test Sun Loan", "Test Sun Scorch", "Test Sun Call"],
    );
    let source = sc.card(A, Battlefield, NAME);
    (sc, source)
}

#[test]
fn only_another_creature_and_true_colorless_mana_qualify() {
    for mana in [true, false] {
        let (mut sc, source) = scene(LENS, mana);
        let bat = sc.card(B, Battlefield, "Test Sun Bat");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("another target creature") && text.contains("tapped"),
            "{text}"
        );
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source)),
            mana
        );
        if mana {
            s.activate(NAME);
            assert_eq!(
                s.options(),
                &[OptionDesc::Target {
                    target: Target::Object(bat)
                }]
            );
        }
    }
}

#[test]
fn restore_under_owner_or_explicit_controller_even_after_source_loss() {
    for take in [true, false] {
        let lens = if take {
            LENS.replace("Tapped$ True", "GainControl$ True").replace(
                "Oracle:Text.",
                "Oracle:Return the exiled creature to the battlefield under your control.",
            )
        } else {
            LENS.to_owned()
        };
        let (mut sc, source) = scene(&lens, true);
        let bat = sc.card(B, Battlefield, "Test Sun Bat");
        sc.counters(bat, CounterKind::PlusOne, 2);
        let mut s = Script::new(sc.build());
        s.cast("Test Sun Loan").target_object(bat).pay().pass_all();
        s.activate(NAME).target_object(bat).pay();
        s.cast("Test Sun Scorch")
            .target_object(source)
            .pay()
            .pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        let id = s.find(B, Battlefield, "Test Sun Bat").unwrap();
        assert_ne!(id, bat);
        assert_eq!(controller_of(&s.st, id), if take { A } else { B });
        assert_eq!(s.st.object(id).tapped, !take);
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
        assert!(s.st.zones.exile.is_empty());
    }
}

#[test]
fn stacked_activations_cannot_find_the_new_permanent_and_tokens_do_not_return() {
    for token in [false, true] {
        let (mut sc, _) = scene(LENS, true);
        sc.card(B, Battlefield, "Test Sun Bat");
        let mut s = Script::new(sc.build());
        let (p, name) = if token {
            s.cast("Test Sun Call").pay().pass_all();
            (A, "Test Sun Fox")
        } else {
            (B, "Test Sun Bat")
        };
        let original = s.find(p, Battlefield, name).unwrap();
        s.activate(NAME).target_object(original).pay();
        s.activate(NAME).target_object(original).pay().pass_all();
        let after = s.find(p, Battlefield, name);
        assert_eq!(after.is_none(), token);
        s.pass_all();
        assert_eq!(s.find(p, Battlefield, name), after);
        assert!(!s.st.objects.contains_key(&original));
    }
}

#[test]
fn reject_inexact_target_memory_and_destination() {
    for (old, new) in [
        ("TargetMin$ 1", "TargetMin$ 0"),
        ("TargetMin$ 1", "TargetMin$ 1 | TargetMax$ 2"),
        ("RememberTargets$ True", "RememberTargets$ False"),
        ("ForgetOtherTargets$ True", "ForgetOtherTargets$ False"),
        ("Defined$ Remembered", "Defined$ Self"),
        ("Origin$ Exile", "Origin$ Graveyard"),
    ] {
        assert!(
            !forge_test_blockers(&LENS.replace(old, new)).is_empty(),
            "{old}"
        );
    }
}
