//! Play permissions after milling a card or exiling it face up.

use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Test Ash Finder";
const FOX: &str = "Test Coal Fox";
const CREATURE: &str = "Name:Test Coal Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";
const REPLACE: &str = "Name:Test Vapor\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ Moved | ValidCard$ Card.!token+OppOwn | Destination$ Graveyard | ActiveZones$ Battlefield | ReplaceWith$ Shift | Description$ Text.\n\
 SVar:Shift:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True\nOracle:Text.";

fn grant(mill: bool) -> String {
    let (effect, zones) = if mill {
        (
            "Mill | NumCards$ 1 | RememberMilled$ True",
            "Graveyard,Exile",
        )
    } else {
        (
            "Dig | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True",
            "Exile",
        )
    };
    format!(
        "Name:{SOURCE}\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Move | TriggerDescription$ Text.\n\
 SVar:Move:DB$ {effect} | Defined$ You | SubAbility$ Allow\n\
 SVar:Allow:DB$ Effect | StaticAbilities$ Permit | ExileOnMoved$ {zones} | RememberObjects$ RememberedCard | SubAbility$ Clear\n\
 SVar:Permit:Mode$ Continuous | EffectZone$ Command | AffectedZone$ {zones} | Affected$ Card.IsRemembered | MayPlay$ True | Description$ Text.\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text."
    )
}

fn scene(mill: bool, top: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&grant(mill), CREATURE, REPLACE], &[]),
        878,
    );
    sc.library(A, "Island", 9);
    sc.library(B, "Swamp", 9);
    sc.card(A, Library, top);
    sc.card(A, Hand, SOURCE);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn resolve(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, SOURCE).unwrap())).join(" ");
    assert!(text.contains("You may play that card this turn"), "{text}");
    s.cast(SOURCE).pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    Script::new(load_json(&save_json(&s.st)).unwrap())
}

#[test]
fn only_the_new_card_is_playable_and_its_mana_cost_remains() {
    for (mill, replace) in [(true, false), (true, true), (false, false)] {
        for mana in [false, true] {
            let mut sc = scene(mill, FOX);
            if replace {
                sc.card(B, Battlefield, "Test Vapor");
            }
            if mana {
                sc.card(A, Battlefield, "Forest");
            }
            sc.card(A, Graveyard, "Mountain");
            sc.card(A, Exile, "Plains");
            let mut s = resolve(sc);
            assert!(
                s.find(A, if mill && !replace { Graveyard } else { Exile }, FOX)
                    .is_some()
            );
            assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
            assert_eq!(s.can_cast(FOX), mana);
            if mana {
                s.cast(FOX).pay().pass_all();
                assert!(s.find(A, Battlefield, FOX).is_some());
                assert!(
                    s.find(A, Battlefield, "Forest")
                        .is_some_and(|id| s.st.object(id).tapped)
                );
            }
        }
    }
}
#[test]
fn one_land_play_and_no_permission_for_the_next_turn() {
    for mill in [false, true] {
        let mut sc = scene(mill, "Mountain");
        sc.card(A, Hand, "Plains");
        let mut s = resolve(sc);
        let can_play = |s: &Script| {
            s.has(|s, o| matches!(o,OptionDesc::PlayLand{card} if s.name(*card)=="Mountain"))
        };
        assert!(can_play(&s));
        s.pick(
            "other land",
            |s, o| matches!(o,OptionDesc::PlayLand{card} if s.name(*card)=="Plains"),
        );
        assert!(!can_play(&s));
        let turn = s.st.turn.turn_number;
        for _ in 0..150 {
            if s.st.turn.turn_number != turn
                && s.st.turn.active == A
                && s.st.turn.step == Step::PrecombatMain
            {
                break;
            }
            s.pass();
        }
        assert_ne!(turn, s.st.turn.turn_number);
        assert_eq!(s.st.turn.active, A);
        assert_eq!(s.st.turn.step, Step::PrecombatMain);
        assert!(!can_play(&s));
    }
}
#[test]
fn a_milled_land_can_be_played_from_either_public_zone() {
    for replace in [false, true] {
        let mut sc = scene(true, "Mountain");
        if replace {
            sc.card(B, Battlefield, "Test Vapor");
        }
        let mut s = resolve(sc);
        s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
        assert!(s.find(A, Battlefield, "Mountain").is_some());
    }
}

#[test]
fn block_other_zones_and_unmatched_or_filtered_permissions() {
    for (mill, old, new) in [
        (true, "NumCards$ 1", "NumCards$ 2"),
        (true, "Defined$ You", "Defined$ Opponent"),
        (true, "AffectedZone$ Graveyard,Exile", "AffectedZone$ Exile"),
        (true, "ExileOnMoved$ Graveyard,Exile", "ExileOnMoved$ Exile"),
        (true, "ExileOnMoved$ Graveyard,Exile | ", ""),
        (true, "Card.IsRemembered", "Creature.IsRemembered"),
        (true, "MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 1"),
        (false, "EffectZone$ Command", "EffectZone$ Library"),
        (
            false,
            "AffectedZone$ Exile",
            "AffectedZone$ Graveyard,Exile",
        ),
        (false, "Card.IsRemembered", "Card.YouOwn"),
        (false, "DigNum$ 1", "DigNum$ 2"),
    ] {
        let script = grant(mill).replace(old, new);
        assert!(!forge_test_blockers(&script).is_empty(), "{old} -> {new}");
    }
}
