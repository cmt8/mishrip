//! D-1675. CR 205.3m, 608.2h, 702.51c and 707.10.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Clear the Hall";
const CLEAR:&str="Name:Test Clear the Hall\nManaCost:1\nTypes:Sorcery\nK:Convoke
A:SP$ ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ Creature.!sharesCreatureTypeWith Convoked,Artifact,Enchantment | SpellDescription$ Text.
Oracle:Convoke\\nExile all creatures that share no creature type with a creature that convoked this spell. Include all artifacts and enchantments.";
const CAT: &str = "Name:Test Mirror Cat\nManaCost:2\nTypes:Creature Cat\nPT:2/2\nOracle:";
const FOX: &str = "Name:Test Mirror Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
const FROG: &str = "Name:Test Mirror Hopper\nManaCost:2\nTypes:Creature Frog\nPT:2/2\nOracle:";
const MACHINE: &str =
    "Name:Test Glass Kitten\nManaCost:2\nTypes:Artifact Creature Cat\nPT:2/2\nOracle:";
const GRACE: &str =
    "Name:Test Hollow Cat\nManaCost:2\nTypes:Enchantment Creature Cat\nPT:2/2\nOracle:";
const SHIFT: &str = "Name:Test Mirror Mask\nManaCost:2\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling";
const BLANK: &str = "Name:Test Plain One\nManaCost:2\nTypes:Creature\nPT:1/1\nOracle:";
const COPY: &str = "Name:Test Repeat Hall\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Return Kitten\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FROGGY: &str = "Name:Test Little Splash\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveCreatureTypes$ True | Types$ Frog | SpellDescription$ Text.\nOracle:Text.";
const BOARD: [&str; 7] = [
    "Test Mirror Cat",
    "Test Mirror Fox",
    "Test Mirror Hopper",
    "Test Glass Kitten",
    "Test Hollow Cat",
    "Test Mirror Mask",
    "Test Plain One",
];

fn setup(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                spell, CAT, FOX, FROG, MACHINE, GRACE, SHIFT, BLANK, COPY, RETURN, FROGGY,
            ],
            &[],
        ),
        1675,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Little Splash",
            "Test Return Kitten",
            "Test Repeat Hall",
        ],
    );
    sc.cards(B, Battlefield, &BOARD);
    sc.card(B, Battlefield, "Forest");
    sc
}
fn cast(s: &mut Script, paid: &[ObjectId]) {
    s.cast(NAME);
    for &id in paid {
        s.pick("convoke", |_, o| {
            *o == OptionDesc::TapToPay {
                source: id,
                mana: None,
            }
        });
    }
    s.pay();
    let stack = s.st.stack.last().unwrap();
    assert_eq!(stack.convokers.len(), paid.len());
}
fn check(s: &Script, survivors: &[usize]) {
    for (i, name) in BOARD.iter().enumerate() {
        let expected = if survivors.contains(&i) {
            Battlefield
        } else {
            Exile
        };
        assert!(
            s.find(B, expected, name).is_some(),
            "{name} expected in {expected:?}"
        );
    }
    assert!(s.find(B, Battlefield, "Forest").is_some());
}

#[test]
fn any_convoker_matches_but_an_independently_affected_type_always_moves() {
    let mut sc = setup(&CLEAR.replace("ManaCost:1", "ManaCost:2"));
    let paid = sc.cards(A, Battlefield, &BOARD[..2]);
    let mut s = Script::new(sc.build());
    let spell = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    for word in [
        "creature type",
        "convoked",
        "all artifacts",
        "all enchantments",
    ] {
        assert!(text.contains(word), "{text}");
    }
    cast(&mut s, &paid);
    s.pass_all();
    check(&s, &[0, 1, 5]);
    assert!(paid.iter().all(|&id| s.st.still_there(id)));
}

#[test]
fn copied_spell_first_exiles_the_artifact_that_convoked_both() {
    let mut sc = setup(CLEAR);
    let id = sc.card(A, Battlefield, BOARD[3]);
    let mut s = Script::new(sc.build());
    cast(&mut s, &[id]);
    s.cast("Test Repeat Hall")
        .target(NAME)
        .pay()
        .pass_all()
        .pass_all();
    check(&s, &[0, 5]);
    assert!(s.find(A, Exile, BOARD[3]).is_some());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    restored.pass_all();
    check(&restored, &[0, 5]);
}
#[test]
fn compare_current_or_last_known_creature_types_at_resolution() {
    for left in [false, true] {
        let mut sc = setup(CLEAR);
        let id = sc.card(A, Battlefield, BOARD[0]);
        let mut s = Script::new(sc.build());
        cast(&mut s, &[id]);
        s.cast("Test Little Splash")
            .target_object(id)
            .pay()
            .pass_all();
        if left {
            s.cast("Test Return Kitten")
                .target_object(id)
                .pay()
                .pass_all();
        }
        s.pass_all();
        check(&s, &[2, 5]);
        assert_eq!(s.st.still_there(id), !left);
    }
}
#[test]
fn a_changeling_protects_only_typed_creatures_and_a_typeless_creature_does_not_even_save_itself() {
    for i in [5, 6] {
        let mut sc = setup(CLEAR);
        let id = sc.card(A, Battlefield, BOARD[i]);
        let mut s = Script::new(sc.build());
        cast(&mut s, &[id]);
        s.pass_all();
        check(&s, if i == 5 { &[0, 1, 2, 5] } else { &[] });
        assert_eq!(s.st.still_there(id), i == 5);
    }
}
#[test]
fn paying_only_mana_leaves_no_exempt_creatures() {
    let mut sc = setup(CLEAR);
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    cast(&mut s, &[]);
    s.pass_all();
    check(&s, &[]);
}
#[test]
fn reject_missing_convoke_and_ambiguous_additional_clauses() {
    for (a, b) in [
        ("K:Convoke\n", ""),
        ("With Convoked", "With Self"),
        ("Convoked,Artifact", "Convoked,Creature"),
        ("Artifact,Enchantment", "Artifact.YouCtrl"),
        ("Exile |", "Hand |"),
        ("Enchantment |", "Enchantment | Defined$ You |"),
    ] {
        assert!(
            !forge_test_blockers(&CLEAR.replace(a, b)).is_empty(),
            "{a} => {b}"
        );
    }
}
