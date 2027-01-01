//! D-604. See docs/rules-notes/d604-crime.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Badge";
const WATCH: &str = "Name:Test Badge\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ CommitCrime | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Notice | TriggerDescription$ Text.\n\
 SVar:Notice:DB$ GainLife | LifeAmount$ 2\nOracle:Whenever you commit a crime, you gain 2 life.";
const BEAR: &str = "Name:Test Night Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nA:AB$ LoseLife | Cost$ T | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SPARK: &str = "Test Night Bear";
const CHILL: &str = "Name:Test Ice\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Hot Wind\nManaCost:1\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 1 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Test Double Cover\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | NumAtt$ +1 | NumDef$ +1 | SpellDescription$ Text.\nOracle:Text.";
const GRAVE: &str = "Name:Test Empty Place\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const ETB: &str = "Name:Test Watch Fire\nManaCost:0\nTypes:Enchantment\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Fire | TriggerDescription$ Text.\nSVar:Fire:DB$ LoseLife | LifeAmount$ 1 | ValidTgts$ Player\nOracle:Text.";
const COPY: &str = "Name:Test Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant.YouCtrl,Sorcery.YouCtrl | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell you control. You may choose new targets for the copy.";
const CHANGE: &str = "Name:Test Redirect\nManaCost:0\nTypes:Instant\nA:SP$ ChangeTargets | TargetType$ Spell | Optional$ True | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Still Air\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BLOCK: &str = "Name:Test Still Room\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str, owner: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                watch, BEAR, CHILL, BOLT, PAIR, GRAVE, ETB, COPY, CHANGE, STOP, BLOCK,
            ],
            &[],
        ),
        604,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
        sc.card(p, Battlefield, SPARK);
        sc.card(p, Graveyard, SPARK);
        sc.card(p, Hand, "Test Ice");
    }
    sc.card(owner, Battlefield, NAME);
    sc.card(A, Battlefield, "Forest");
    sc.cards(
        A,
        Hand,
        &[
            "Test Hot Wind",
            "Test Double Cover",
            "Test Empty Place",
            "Test Watch Fire",
            "Test Echo",
            "Test Redirect",
            "Test Still Air",
            "Test Still Room",
        ],
    );
    sc
}
fn count(s: &Script) -> usize {
    s.count(
        |e| matches!(e,Event::Triggered{ability,..} if s.st.catalog.get(ability.card).name==NAME),
    )
}
#[test]
fn opponents_and_their_cards_or_permanents_qualify_once_per_spell() {
    for p in [A, B] {
        let mut s = Script::new(scene(WATCH, A).build());
        let id = s.find(A, Battlefield, NAME).unwrap();
        assert!(
            rules_text(s.st.card_def(id))
                .join(" ")
                .contains("Whenever you commit a crime")
        );
        s.cast("Test Ice").target_player(p).pass_all();
        assert_eq!(count(&s), usize::from(p != A));
        let mut s = Script::new(scene(WATCH, A).build());
        let id = s.find(p, Graveyard, SPARK).unwrap();
        s.cast("Test Empty Place").target_object(id);
        assert_eq!(count(&s), usize::from(p != A));
    }
    let mut s = Script::new(scene(WATCH, A).build());
    let b = s.find(B, Battlefield, SPARK).unwrap();
    let c = s.find(C, Battlefield, SPARK).unwrap();
    s.cast("Test Double Cover")
        .target_object(b)
        .target_object(c);
    assert_eq!(count(&s), 1);
    assert_eq!(s.st.stack.len(), 2);
}
#[test]
fn finish_paying_before_detecting_the_crime_and_resume_after_save() {
    let mut s = Script::new(scene(WATCH, A).build());
    let id = s.find(B, Battlefield, SPARK).unwrap();
    s.cast("Test Hot Wind").target_object(id);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert_eq!(count(&s), 0);
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        assert_eq!(count(g), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn activations_and_targeted_triggers_have_the_same_once_each_turn_limit() {
    for limited in [false, true] {
        let mut watch = WATCH
            .replace("ValidPlayer$ You", "ValidPlayer$ Opponent")
            .replace("you commit", "an opponent commits");
        if limited {
            watch = watch.replace("Execute$ Notice", "Execute$ Notice | ActivationLimit$ 1");
        }
        let mut s = Script::new(scene(&watch, C).build());
        // The third player notices A targeting B.
        s.activate(SPARK).target_player(B).pass_all().pass_all();
        assert_eq!(s.st.player(C).life, 42);
        s.cast("Test Watch Fire").pass_all().target_player(B);
        assert_eq!(count(&s), if limited { 1 } else { 2 });
    }
}
#[test]
fn opponents_spells_and_abilities_on_the_stack_qualify() {
    for spell in [true, false] {
        let mut s = Script::new(scene(WATCH, A).build());
        s.pass();
        if spell {
            s.cast("Test Ice");
        } else {
            s.activate(SPARK);
        }
        s.target_player(B);
        let id = s.st.stack[0].id;
        s.pass()
            .pass()
            .cast(if spell {
                "Test Still Air"
            } else {
                "Test Still Room"
            })
            .target_object(id);
        assert_eq!(count(&s), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 42);
    }
}
#[test]
fn copying_or_retargeting_with_new_opposing_targets_is_not_an_announcement() {
    for spell in ["Test Echo", "Test Redirect"] {
        let mut s = Script::new(scene(WATCH, A).build());
        s.cast("Test Ice").target_player(A);
        let original = s.st.stack[0].id;
        s.cast(spell)
            .target_object(original)
            .pass_all()
            .target_player(B);
        assert_eq!(count(&s), 0);
        s.pass_all();
        assert_eq!(s.st.player(B).life, 39);
    }
}
#[test]
fn reject_unsupported_actors_and_qualifications() {
    for bad in [
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ Player.Blue"),
        WATCH.replace("TriggerZones$ Battlefield", "TriggerZones$ Hand"),
        WATCH.replace("Execute$ Notice", "Execute$ Notice | ActivationLimit$ 2"),
        WATCH.replace("Execute$ Notice", "Execute$ Notice | ValidCard$ Spell"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
