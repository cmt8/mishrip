//! D-425. See docs/rules-notes/d425-chosen-entry-counters.md.
use card_model::{Chosen, CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Gathered Choir";
const CHOIR:&str="Name:Test Gathered Choir
ManaCost:0
Types:Artifact
R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ Select | ReplacementResult$ Updated | Description$ Text.
SVar:Select:DB$ ChooseType | Defined$ You | Type$ Creature | SubAbility$ Sing
SVar:Sing:DB$ PutCounter | ETB$ True | Defined$ Self | CounterType$ VERSE | CounterNum$ X
SVar:X:Count$Valid Creature.ChosenType+YouCtrl
S:Mode$ Continuous | Affected$ Creature.ChosenType+YouCtrl | AddPower$ Y | AddToughness$ Y | Description$ Text.
SVar:Y:Count$CardCounters.VERSE
Oracle:As this artifact enters, choose a creature type. This artifact enters with a verse counter on it for each creature of the chosen type you control. Creatures you control of the chosen type get +1/+1 for each verse counter on it.";
const BIRD: &str = "Name:Test Chorus Finch\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:";
const FROG: &str = "Name:Test Chorus Frog\nManaCost:0\nTypes:Creature Frog\nPT:2/2\nOracle:";
const OTHER: &str = "Name:Test Many Voices\nManaCost:0\nTypes:Creature Shapeshifter\nPT:2/3\nK:Changeling\nOracle:Changeling";
const COPY: &str = "Name:Test Echo Sound\nManaCost:0\nTypes:Sorcery\nA:SP$ CopyPermanent | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Create a token that's a copy of target artifact.";
const MORE: &str = "Name:Test Amplify\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ VERSE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Harmony\nManaCost:0\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Artifact.YouCtrl+inZoneBattlefield | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene(choir: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[choir, BIRD, FROG, OTHER, COPY, MORE, DOUBLE], &[]),
        425,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn choose(s: &mut Script, ty: &str) {
    assert!(matches!(s.kind(), ChoiceKind::Choose { .. }));
    assert_eq!(s.who(), A);
    s.pick(
        "choose type",
        |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()==ty),
    );
}
fn verses(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id)
        .counters_of(CounterKind::Named(CounterName::new("verse").unwrap()))
}
#[test]
fn cr_614_12a_counts_only_matching_permanents_and_cr_607_2d_keeps_the_choice() {
    let mut sc = scene(CHOIR);
    let id = sc.card(A, Hand, NAME);
    sc.cards(A, Hand, &["Test Chorus Finch", "Test Amplify"]);
    let bird = sc.card(A, Battlefield, "Test Chorus Finch");
    let frog = sc.card(A, Battlefield, "Test Chorus Frog");
    let both = sc.card(A, Battlefield, "Test Many Voices");
    let theirs = sc.card(B, Battlefield, "Test Chorus Finch");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("choose a creature type")
            && text.contains("a verse counter on it for each creature")
            && text.contains("chosen type"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all();
    assert!(s.find(A, Battlefield, NAME).is_none());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        choose(g, "Bird");
        let choir = g.find(A, Battlefield, NAME).unwrap();
        assert_eq!(verses(g, choir), 2);
        let view = player_view(&g.st, B);
        let seen = view.battlefield.iter().find(|o| o.id == choir).unwrap();
        assert!(matches!(seen.chosen.as_slice(),[Chosen::CreatureType(t)] if t.name()=="Bird"));
        assert_eq!(chars(&g.st, bird).power, Some(3));
        assert_eq!(chars(&g.st, both).power, Some(4));
        assert_eq!(chars(&g.st, frog).power, Some(2));
        assert_eq!(chars(&g.st, theirs).power, Some(1));
        g.cast("Test Chorus Finch").pay().pass_all();
        assert_eq!(verses(g, choir), 2);
        g.cast("Test Amplify").target_object(choir).pay().pass_all();
        assert_eq!(chars(&g.st, bird).power, Some(4));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_616_1_counter_replacements_can_apply_after_the_choice() {
    for (choice, n) in [("Bird", 2), ("Frog", 0)] {
        let mut sc = scene(CHOIR);
        sc.card(A, Hand, NAME);
        sc.cards(A, Battlefield, &["Test Harmony", "Test Chorus Finch"]);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all();
        choose(&mut s, choice);
        let id = s.find(A, Battlefield, NAME).unwrap();
        assert_eq!(verses(&s, id), n);
        assert_eq!(s.st.object(id).chosen.len(), 1);
    }
}
#[test]
fn cr_707_2_copy_chooses_again_and_uses_its_own_count() {
    let mut sc = scene(CHOIR);
    sc.cards(A, Hand, &[NAME, "Test Echo Sound"]);
    sc.cards(A, Battlefield, &["Test Chorus Finch", "Test Chorus Finch"]);
    let frog = sc.card(A, Battlefield, "Test Chorus Frog");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    choose(&mut s, "Bird");
    let own = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Echo Sound")
        .target_object(own)
        .pay()
        .pass_all();
    choose(&mut s, "Frog");
    let copied = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).is_token)
        .unwrap();
    assert_eq!(verses(&s, own), 2);
    assert_eq!(verses(&s, copied), 1);
    assert_eq!(chars(&s.st, frog).power, Some(3));
}
#[test]
fn cr_614_12_the_choosing_permanent_is_not_yet_on_the_battlefield() {
    let mut sc = scene(&CHOIR.replace("Types:Artifact", "Types:Artifact Creature Bird\nPT:1/1"));
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    choose(&mut s, "Bird");
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(verses(&s, id), 0);
    assert_eq!(chars(&s.st, id).power, Some(1));
}
#[test]
fn reject_unlinked_counts_incorrect_recipients_and_extra_instructions() {
    for bad in [
        CHOIR.replace("Defined$ You", "Defined$ Opponent"),
        CHOIR.replace("Defined$ Self", "Defined$ ReplacedCard"),
        CHOIR.replace("ETB$ True", "ETB$ False"),
        CHOIR.replace("Type$ Creature", "Type$ Card"),
        CHOIR.replace(
            "Count$Valid Creature.ChosenType+YouCtrl",
            "Count$Valid Creature.YouCtrl",
        ),
        CHOIR.replace("CounterNum$ X", "CounterNum$ X | SubAbility$ More"),
        CHOIR.replace("SubAbility$ Sing", "SubAbility$ Select"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
