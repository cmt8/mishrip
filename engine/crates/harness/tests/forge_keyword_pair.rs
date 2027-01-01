//! CR 607.2d, 614.12a. A linked public choice of two abilities.
use card_model::{
    ChoiceOf, Chosen,
    Keyword::{self, Flying, Haste, Trample},
    KeywordPair::{self, FirstSecond, FirstThird, SecondThird},
};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MENU: [Keyword; 3] = [Flying, Haste, Trample];
const NAME: &str = "Test Kit Leader";
const LEADER:&str="Name:Test Kit Leader
ManaCost:0
Types:Creature Elf
PT:1/2
K:ETBReplacement:Other:Kit
SVar:Kit:DB$ GenericChoice | Choices$ Wind,Sand,Rock | SpellDescription$ Text.
SVar:Wind:DB$ StoreSVar | SVar$ Air | Type$ Number | Expression$ 1
SVar:Sand:DB$ StoreSVar | SVar$ Dust | Type$ Number | Expression$ 1
SVar:Rock:DB$ StoreSVar | SVar$ Hill | Type$ Number | Expression$ 1
S:Mode$ Continuous | Affected$ Elf.YouCtrl | AddKeyword$ Flying & Haste | CheckSVar$ Air | SVarCompare$ EQ1
S:Mode$ Continuous | Affected$ Elf.YouCtrl | AddKeyword$ Haste & Trample | CheckSVar$ Dust | SVarCompare$ EQ1 | Secondary$ True
S:Mode$ Continuous | Affected$ Elf.YouCtrl | AddKeyword$ Flying & Trample | CheckSVar$ Hill | SVarCompare$ EQ1 | Secondary$ True
S:Mode$ Continuous | Affected$ Elf.YouCtrl | AddPower$ 1 | AddToughness$ 1 | IsPresent$ Elf.YouCtrl | PresentCompare$ GE2
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ ClearWind | Static$ True
SVar:ClearWind:DB$ StoreSVar | Type$ Number | SVar$ Air | Expression$ 0 | SubAbility$ ClearSand
SVar:ClearSand:DB$ StoreSVar | Type$ Number | SVar$ Dust | Expression$ 0 | SubAbility$ ClearRock
SVar:ClearRock:DB$ StoreSVar | Type$ Number | SVar$ Hill | Expression$ 0
SVar:Air:Number$0
SVar:Dust:Number$0
SVar:Hill:Number$0
Oracle:Text.";
const ELF: &str = "Name:Test Kit Scout\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nOracle:";
const MOVE: &str = "Name:Test Kit Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Kit Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Kit Swap\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[LEADER, ELF, MOVE, COPY, TAKE], &[]),
        1747,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[NAME, "Test Kit Scout", "Test Kit Recall", "Test Kit Echo"],
    );
    sc
}

fn pick(s: &mut Script, pair: KeywordPair) {
    s.pick(
        "pair",
        |_, o| matches!(o,OptionDesc::KeywordPair(value) if *value==pair),
    );
}

fn abilities(s: &Script, id: ObjectId, expected: &[Keyword]) {
    let c = chars(&s.st, id);
    for k in MENU {
        assert_eq!(c.has(k), expected.contains(&k), "{k:?}");
    }
}

#[test]
fn cr_614_12a_each_pair_is_one_saved_choice_and_only_your_elves_get_it() {
    for (pair, selected) in [
        (FirstSecond(MENU), [Flying, Haste]),
        (SecondThird(MENU), [Haste, Trample]),
        (FirstThird(MENU), [Flying, Trample]),
    ] {
        let mut sc = setup();
        let enemy = sc.card(B, Battlefield, "Test Kit Scout");
        let mut s = Script::new(sc.build());
        let hand = s.find(A, Hand, NAME).unwrap();
        let text = card_model::describe::rules_text(s.st.card_def(hand)).join(" ");
        for part in ["two abilities from among", "each of the chosen abilities"] {
            assert!(text.contains(part), "{text}");
        }
        s.cast(NAME).pass_all();
        assert!(matches!(
            s.kind(),
            ChoiceKind::Choose {
                what: ChoiceOf::KeywordPair(MENU),
                ..
            }
        ));
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 3);
        assert!(s.find(A, Battlefield, NAME).is_none());
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        pick(&mut g, pair);
        let id = g.find(A, Battlefield, NAME).unwrap();
        assert_eq!(g.st.object(id).chosen, [Chosen::KeywordPair(pair)]);
        abilities(&g, id, &selected);
        assert_eq!(chars(&g.st, id).power, Some(1));
        g.cast("Test Kit Scout").pass_all();
        abilities(
            &g,
            g.find(A, Battlefield, "Test Kit Scout").unwrap(),
            &selected,
        );
        abilities(&g, enemy, &[]);
        assert_eq!(chars(&g.st, id).power, Some(2));
    }
}

#[test]
fn cr_707_5_entry_copy_chooses_again_and_bounce_clears_the_original() {
    let mut s = Script::new(setup().build());
    s.cast(NAME).pass_all();
    pick(&mut s, FirstSecond(MENU));
    let original = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Kit Echo").target(NAME).pass_all();
    pick(&mut s, SecondThird(MENU));
    let copy = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| id != original)
        .unwrap();
    abilities(&s, copy, &MENU);
    abilities(&s, original, &MENU);
    s.cast("Test Kit Recall").target_object(original).pass_all();
    abilities(&s, copy, &[Haste, Trample]);
    let returned = s.find(A, Hand, NAME).unwrap();
    assert!(s.st.object(returned).chosen.is_empty());
    s.cast(NAME).pass_all();
    pick(&mut s, FirstThird(MENU));
    abilities(&s, copy, &MENU);
}

#[test]
fn cr_613_1f_the_menu_stays_the_recipients_change() {
    let mut sc = setup();
    sc.card(B, Hand, "Test Kit Swap");
    let enemy = sc.card(B, Battlefield, "Test Kit Scout");
    let own = sc.card(A, Battlefield, "Test Kit Scout");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    pick(&mut s, FirstThird(MENU));
    abilities(&s, enemy, &[]);
    abilities(&s, own, &[Flying, Trample]);
    s.pass().cast("Test Kit Swap").target(NAME).pass_all();
    abilities(&s, enemy, &[Flying, Trample]);
    abilities(&s, own, &[]);
}

#[test]
fn no_other_choices_targets_or_side_effects() {
    for bad in [
        LEADER.replace("Wind,Sand,Rock", "Wind,Sand,Wind"),
        LEADER.replace("Flying & Trample", "Haste & Trample"),
        LEADER.replace("Trample", "Flying"),
        LEADER.replace("Hill:Number$0", "Hill:Number$1"),
        LEADER.replace("SVar$ Hill | Expression$ 0", "SVar$ Air | Expression$ 0"),
        LEADER.replacen("Elf.YouCtrl", "Elf.OppCtrl", 1),
        LEADER.replace("Static$ True", "Static$ True | OptionalDecider$ You"),
        LEADER.replace("SpellDescription$ Text.", "SubAbility$ ClearWind"),
        LEADER.replace("CheckSVar$ Air", "CheckSVar$ Dust"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
