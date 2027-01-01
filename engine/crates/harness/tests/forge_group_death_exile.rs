//! D-2269. One instruction deals damage to a group. The replacement
//! follows each recipient of actual damage through the rest of the turn.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ashfall";
const BIRD: &str = "Test Storm Finch";
const SAGE: &str = "Test Storm Sage";
const WAVE:&str="Name:Test Ashfall
ManaCost:0
Types:Instant
A:SP$ DamageAll | ValidCards$ Creature | NumDmg$ 2 | RememberDamaged$ True | ReplaceDyingDefined$ Remembered | SubAbility$ Forget | SpellDescription$ Text.
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
Oracle:Deal damage. If a creature dealt damage this way would die this turn, exile it instead.";
const FINCH: &str = "Name:Test Storm Finch\nManaCost:2\nTypes:Creature Bird\nPT:2/5\nOracle:";
const FOX: &str = "Name:Test Storm Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const WALKER: &str = "Name:Test Storm Sage\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Storm End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const WAKE: &str = "Name:Test Storm Wake\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Planeswalker | Types$ Creature | Power$ 3 | Toughness$ 3 | SpellDescription$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test Storm Sleep\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Types$ Enchantment | RemoveCardTypes$ True | RemoveCreatureTypes$ True | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Storm Coat\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Storm Flare\nManaCost:1\nTypes:Enchantment\nR:Event$ DamageDone | ActiveZones$ Battlefield | ReplaceWith$ Boost | Description$ Text.\nSVar:Boost:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N\nSVar:N:ReplaceCount$DamageAmount/Twice\nOracle:Text.";
const BLINK:&str="Name:Test Storm Flash\nManaCost:0\nTypes:Instant
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";

fn scene(wave: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                wave, FINCH, FOX, WALKER, KILL, WAKE, STONE, WARD, DOUBLE, BLINK,
            ],
            &[],
        ),
        2269,
    );
    sc.turn(A, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &[NAME, "Test Storm End", "Test Storm End"]);
    sc
}
#[test]
fn cr_704_4_lethal_damage_is_replaced_and_nonlethal_damage_can_still_matter() {
    let mut sc = scene(WAVE);
    let bird = sc.card(A, Battlefield, BIRD);
    let shielded = sc.card(B, Battlefield, BIRD);
    sc.counters(shielded, CounterKind::SHIELD, 1);
    sc.card(B, Battlefield, "Test Storm Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("each creature")
            && text.contains("a creature dealt damage this way would die this turn"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    assert!(s.find(B, Exile, "Test Storm Fox").is_some());
    assert_eq!(s.st.object(bird).damage_marked, 2);
    assert_eq!(s.st.object(shielded).damage_marked, 0);
    s.cast("Test Storm End").target_object(bird).pass_all();
    s.cast("Test Storm End").target_object(shielded).pass_all();
    assert!(s.find(A, Exile, BIRD).is_some());
    assert!(s.find(B, Graveyard, BIRD).is_some());
}

#[test]
fn cr_616_1_an_interrupted_batch_uses_final_amounts_even_after_reload() {
    let mut sc = scene(WAVE);
    let source = sc.card(A, Battlefield, "Test Storm Flare");
    let other = sc.card(A, Battlefield, BIRD);
    let bird = sc.card(B, Battlefield, BIRD);
    sc.card(A, Hand, "Test Storm Coat");
    let mut s = Script::new(sc.build());
    s.cast("Test Storm Coat")
        .target_object(bird)
        .pass_all()
        .cast(NAME)
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
    for first in [true, false] {
        let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
        resumed.pick("order replacements", |_, o| {
            matches!(o,OptionDesc::Replacement{source:id,..}if *id==source) == first
        });
        assert_eq!(
            resumed.st.object(bird).damage_marked,
            if first { 2 } else { 0 }
        );
        assert_eq!(resumed.st.object(other).damage_marked, 4);
        resumed
            .cast("Test Storm End")
            .target_object(bird)
            .pass_all();
        resumed
            .cast("Test Storm End")
            .target_object(other)
            .pass_all();
        assert!(
            resumed
                .find(B, if first { Exile } else { Graveyard }, BIRD)
                .is_some()
        );
        assert!(resumed.find(A, Exile, BIRD).is_some());
    }
}
#[test]
fn cr_614_1a_consult_creature_status_at_death_even_if_the_hit_was_to_a_planeswalker() {
    for (permanents, wake) in [(true, false), (false, false), (false, true)] {
        let mut wave = WAVE.replace("ValidCards$ Creature", "ValidCards$ Creature,Planeswalker");
        if permanents {
            wave = wave.replace("If a creature", "If a permanent");
        }
        let mut sc = scene(&wave);
        let sage = sc.card(B, Battlefield, SAGE);
        sc.counters(sage, CounterKind::LOYALTY, 4);
        sc.card(A, Hand, "Test Storm Wake");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        assert_eq!(s.st.object(sage).counters_of(CounterKind::LOYALTY), 2);
        if wake {
            s.cast("Test Storm Wake").target_object(sage).pass_all();
            assert!(chars(&s.st, sage).is(card_model::CardType::Creature));
        }
        s.cast("Test Storm End").target_object(sage).pass_all();
        assert!(
            s.find(B, if permanents || wake { Exile } else { Graveyard }, SAGE)
                .is_some()
        );
    }
}

#[test]
fn cr_400_7_a_new_object_a_noncreature_and_a_new_turn_escape_the_creature_replacement() {
    for escape in ["Test Storm Sleep", "Test Storm Flash", "cleanup"] {
        let mut sc = scene(WAVE);
        let bird = sc.card(B, Battlefield, BIRD);
        if escape != "cleanup" {
            sc.card(A, Hand, escape);
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        if escape == "cleanup" {
            s.pass_all();
            assert_eq!(s.st.turn.step, Step::Upkeep);
            s.pass();
        } else {
            s.cast(escape).target_object(bird).pass_all();
        }
        let current = s.find(B, Battlefield, BIRD).unwrap();
        s.cast("Test Storm End").target_object(current).pass_all();
        assert!(s.find(B, Graveyard, BIRD).is_some());
    }
}
#[test]
fn ambiguous_or_unlinked_groups_stay_blocked() {
    for bad in [
        WAVE.replace("RememberDamaged$ True", "RememberDamaged$ False"),
        WAVE.replace("Defined$ Remembered", "Defined$ Targeted"),
        WAVE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        WAVE.replace("If a creature", "If a planeswalker"),
        WAVE.replace("this turn", "next turn"),
        format!(
            "{WAVE} If a permanent dealt damage this way would die this turn, exile it instead."
        ),
        WAVE.replace(
            "ValidCards$ Creature",
            "ValidCards$ Creature | ValidPlayers$ Player",
        ),
        WAVE.replace("NumDmg$ 2", "NumDmg$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
