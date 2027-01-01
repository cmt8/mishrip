//! D-1723. The Army is chosen before the reflexive trigger
//! targets a creature. Recheck current power and use departure LKI.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sky Caller";
const CALL:&str="Name:Test Sky Caller
ManaCost:0
Types:Creature Human
PT:7/7
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ March | TriggerDescription$ Text.
SVar:March:DB$ Amass | Type$ Goblin | Num$ 2 | RememberAmass$ True | SubAbility$ Watch
SVar:Watch:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Card | RememberObjects$ Remembered | Execute$ Take | SubAbility$ Forget | TriggerDescription$ Text.
SVar:Take:DB$ GainControl | ValidTgts$ Creature.nonLegendary+powerLEX+OppCtrl | LoseControl$ EOT | Untap$ True | AddKWs$ Haste
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
SVar:X:TriggerRemembered$CardPower
Oracle:When this creature enters, amass Goblins 2. When you do, gain control of target nonlegendary creature an opponent controls with power less than or equal to the amassed Army's power until end of turn. Untap it. It gains haste until end of turn.";
const ARMY: &str = "Name:Test Tiny Band\nManaCost:no cost\nColors:black\nTypes:Creature Goblin Army\nPT:0/0\nOracle:Text.";
const VETERAN: &str =
    "Name:Test Stone Cohort\nManaCost:3\nTypes:Creature Elf Army\nPT:2/4\nOracle:";
const SMALL: &str = "Name:Test Sky Lynx\nManaCost:2\nTypes:Creature Cat\nPT:2/1\nOracle:";
const LARGE: &str = "Name:Test Sky Hound\nManaCost:3\nTypes:Creature Dog\nPT:4/5\nOracle:";
const FAMOUS: &str =
    "Name:Test Sky Hero\nManaCost:1\nTypes:Legendary Creature Cat\nPT:1/1\nOracle:";
const BREAK: &str = "Name:Test Scatter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PUMP: &str = "Name:Test Rain\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +0 | SpellDescription$ Text.\nOracle:Text.";
const LESS: &str = "Name:Test Wind\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -1 | NumDef$ +0 | SpellDescription$ Text.\nOracle:Text.";
fn scene(raw: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[raw, VETERAN, SMALL, LARGE, FAMOUS, BREAK, PUMP, LESS],
            &[("b_0_0_goblin_army", ARMY)],
        ),
        1723,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(A, Hand, &[NAME, "Test Scatter", "Test Rain", "Test Wind"]);
    let tiny = sc.card(B, Battlefield, "Test Sky Lynx");
    sc.tapped(tiny);
    sc.cards(B, Battlefield, &["Test Sky Hound", "Test Sky Hero"]);
    sc.card(A, Battlefield, "Test Sky Lynx");
    sc
}
fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    s
}
fn target(s: &Script, player: PlayerId, name: &str) -> ObjectId {
    s.find(player, Battlefield, name).unwrap()
}
fn legal(s: &Script, player: PlayerId, name: &str) -> bool {
    s.options().contains(&OptionDesc::Target {
        target: Target::Object(target(s, player, name)),
    })
}
#[test]
fn the_new_army_sets_the_limit_before_targets_are_chosen() {
    let mut s = start(scene(CALL));
    let small = target(&s, B, "Test Sky Lynx");
    let words = rules_text(s.st.card_def(target(&s, A, NAME))).join(" ");
    assert!(
        words.contains("the amassed Army's power")
            && words.contains("nonlegendary creature an opponent controls"),
        "{words}"
    );
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(small)
        }]
    );
    s.target_object(small).pass_all();
    assert_eq!(chars(&s.st, small).controller, A);
    assert!(!s.st.object(small).tapped);
    assert!(chars(&s.st, small).has(Keyword::Haste));
    for _ in 0..12 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(chars(&s.st, small).controller, B);
    assert!(!chars(&s.st, small).has(Keyword::Haste));
}
#[test]
fn the_filter_can_permit_your_own_creatures_and_legendary_creatures() {
    let s = start(scene(&CALL.replace(
        "Creature.nonLegendary+powerLEX+OppCtrl",
        "Creature.powerLEX",
    )));
    assert!(legal(&s, A, "Test Sky Lynx"));
    assert!(legal(&s, B, "Test Sky Hero"));
    assert!(!legal(&s, B, "Test Sky Hound"));
}
#[test]
fn each_power_is_checked_anew_on_resolution() {
    for (spell, boost) in [("Test Rain", true), ("Test Wind", false)] {
        let mut s = start(scene(CALL));
        let small = target(&s, B, "Test Sky Lynx");
        let army = target(&s, A, "Test Tiny Band");
        s.target_object(small)
            .cast(spell)
            .target_object(if boost { small } else { army })
            .pass_all()
            .pass_all();
        assert_eq!(chars(&s.st, small).controller, B);
        assert!(s.st.object(small).tapped && !chars(&s.st, small).has(Keyword::Haste));
    }
}
#[test]
fn the_actual_choice_controls_the_ceiling_and_its_last_power_survives_a_reload() {
    let mut sc = scene(CALL);
    let first = sc.card(A, Battlefield, "Test Stone Cohort");
    let other = sc.card(A, Battlefield, "Test Stone Cohort");
    sc.counters(other, CounterKind::PlusOne, 1);
    let mut s = start(sc);
    assert!(matches!(s.kind(), ChoiceKind::Amass { .. }));
    s.pick("first army", |_, o| *o == OptionDesc::Card { card: first });
    assert!(legal(&s, B, "Test Sky Hound"));
    assert!(!legal(&s, B, "Test Sky Hero"));
    let hound = target(&s, B, "Test Sky Hound");
    s.target_object(hound)
        .cast("Test Scatter")
        .target_object(first)
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(chars(&g.st, hound).controller, A);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn reject_mismatched_triggers_amounts_and_missing_memories() {
    for bad in [
        CALL.replace(
            "TriggerRemembered$CardPower",
            "TriggerRemembered$CardToughness",
        ),
        CALL.replace("RememberObjects$ Remembered | ", ""),
        CALL.replace("RememberAmass$ True | ", ""),
        CALL.replace("Creature.nonLegendary+", "Artifact.nonLegendary+"),
    ] {
        assert!(
            forge_test_blockers(&bad)
                .iter()
                .any(|b| !b.starts_with("token:")),
            "{bad}"
        );
    }
}

// D-2205. The original spell is the damage source. The Army
// selected while resolving amass supplies the amount.
const SORTIE:&str="Name:Test Sky Caller
ManaCost:0
Types:Sorcery
A:SP$ Amass | Type$ Goblin | Num$ 1 | RememberAmass$ True | SubAbility$ Watch
SVar:Watch:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | RememberObjects$ Remembered | Execute$ Volley | SubAbility$ Forget | TriggerDescription$ Text.
SVar:Volley:DB$ DealDamage | ValidTgts$ Creature.OppCtrl | NumDmg$ N
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
SVar:N:TriggerRemembered$CardPower
Oracle:Text.";

#[test]
fn cr_701_47c_damage_uses_the_chosen_army_and_its_last_known_power() {
    for (response, expected) in [("Test Scatter", 3), ("Test Rain", 4), ("Test Wind", 2)] {
        let mut sc = scene(SORTIE);
        let first = sc.card(A, Battlefield, "Test Stone Cohort");
        let other = sc.card(A, Battlefield, "Test Stone Cohort");
        sc.counters(other, CounterKind::PlusOne, 5);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay();
        let source = s.st.stack[0].id;
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(words.contains("the amassed Army's power"), "{words}");
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::Amass { .. }));
        s.pick("first army", |_, o| *o == OptionDesc::Card { card: first });
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert!(!legal(&s, A, "Test Sky Lynx"));
        assert!(legal(&s, B, "Test Sky Hero") && legal(&s, B, "Test Sky Hound"));
        let hound = target(&s, B, "Test Sky Hound");
        s.target_object(hound)
            .cast(response)
            .target_object(first)
            .pay()
            .pass_all();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.count(|e| matches!(e,engine_core::Event::DamageDealt{source:id,amount,combat:false,..} if *id==source && *amount==expected)),1);
            assert_eq!(g.st.object(hound).damage_marked, expected);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn cr_608_2b_no_damage_if_the_target_is_gone() {
    let mut s = Script::new(scene(SORTIE).build());
    s.cast(NAME).pay().pass_all();
    let hound = target(&s, B, "Test Sky Hound");
    assert_eq!(chars(&s.st, target(&s, A, "Test Tiny Band")).power, Some(1));
    s.target_object(hound)
        .cast("Test Scatter")
        .target_object(hound)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(
        s.count(|e| matches!(e, engine_core::Event::DamageDealt { .. })),
        0
    );
    for bad in [
        SORTIE.replace("RememberAmass$ True | ", ""),
        SORTIE.replace("RememberObjects$ Remembered | ", ""),
        SORTIE.replace("Creature.OppCtrl", "Any"),
        SORTIE.replace(
            "TriggerRemembered$CardPower",
            "TriggerRemembered$CardToughness",
        ),
    ] {
        assert!(
            forge_test_blockers(&bad)
                .iter()
                .any(|b| !b.starts_with("token:")),
            "{bad}"
        );
    }
}
