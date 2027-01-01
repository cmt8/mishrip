//! D-2371. See docs/rules-notes/d2371-alternative-resolution.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRONT: &str = "Test Lake Scout";
const BACK: &str = "Test Lake Trip";
const QUEST: &str = "Name:Test Lake Scout
ManaCost:0
Types:Creature Elf
PT:2/2
AlternateMode:Adventure
Oracle:

ALTERNATE

Name:Test Lake Trip
ManaCost:0
Types:Instant Adventure
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";
const ASH:&str="Name:Test Lake Ash
ManaCost:1
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.
SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";
const WINDOW:&str="Name:Test Lake Window
ManaCost:1
Types:Artifact
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayPlay$ True | Description$ Text.
Oracle:Text.";
const STOP: &str = "Name:Test Lake Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn scene(omen: bool) -> Scenario {
    let card = if omen {
        QUEST.replace("Adventure", "Omen")
    } else {
        QUEST.into()
    };
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&card, ASH, WINDOW, STOP], &[]),
        2371,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc.card(A, Battlefield, "Test Lake Window");
    sc.card(B, Battlefield, "Test Lake Ash");
    sc.card(A, Library, FRONT);
    sc
}

#[test]
fn choosing_the_adventure_grants_play_but_an_external_exile_does_not() {
    let mut s = Script::new(scene(false).build());
    s.cast_face(BACK).pay();
    let spell = s.st.stack[0].id;
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, A));
    assert_eq!(s.options().len(), 2);
    let mut other = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pick("on adventure", |_, o| {
        *o == OptionDesc::ResolveAdventure { spell }
    });
    other.pick("external exile", |_, o| {
        matches!(o, OptionDesc::Replacement { .. })
    });
    for (g, can_play) in [(&mut s, true), (&mut other, false)] {
        let id = g.find(A, Exile, FRONT).unwrap();
        assert_eq!(g.st.object(id).adventure, can_play.then_some(A));
        assert_eq!(g.can_cast(FRONT), can_play);
    }
    s.cast(FRONT).pay().pass_all();
    assert!(s.find(A, Battlefield, FRONT).is_some());
}

#[test]
fn only_the_omen_shuffles() {
    for shuffle in [true, false] {
        let mut s = Script::new(scene(true).build());
        s.cast_face(BACK).pay();
        let spell = s.st.stack[0].id;
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        if shuffle {
            s.pick("shuffle", |_, o| *o == OptionDesc::ResolveOmen { spell });
        } else {
            s.pick("external exile", |_, o| {
                matches!(o, OptionDesc::Replacement { .. })
            });
        }
        assert!(
            s.find(A, if shuffle { Library } else { Exile }, FRONT)
                .is_some()
        );
        assert_eq!(
            s.count(|e| matches!(e,Event::Shuffled{player} if *player==A)),
            usize::from(shuffle)
        );
    }
}

#[test]
fn countering_a_nonhand_spell_never_applies_the_resolution_rule() {
    for omen in [true, false] {
        let mut sc = scene(omen);
        sc.card(B, Hand, "Test Lake Stop");
        let mut s = Script::new(sc.build());
        s.cast_face(BACK)
            .pay()
            .pass()
            .cast("Test Lake Stop")
            .target(BACK)
            .pay()
            .pass_all();
        assert!(s.st.stack.is_empty());
        let id = s.find(A, Exile, FRONT).unwrap();
        assert!(s.st.object(id).adventure.is_none());
        assert_eq!(s.st.player(A).life, 40);
        assert!(!s.can_cast(FRONT));
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    }
}
