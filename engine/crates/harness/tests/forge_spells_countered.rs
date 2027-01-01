//! D-389. Invented games. See docs/rules-notes/d389-spells-countered.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Tide Bell\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ Countered | ValidCause$ SpellAbility.YouCtrl | ValidSA$ Spell | TriggerZones$ Battlefield | Execute$ Study | TriggerDescription$ Text.\n\
 SVar:Study:AB$ Discard | Cost$ Draw<1/You> | Mode$ TgtChoose | Defined$ You | NumCards$ 1\nOracle:Text.";
const CAST: &str = "Name:Test Tide Mirror\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ Countered | ValidCard$ Card.wasCastByYou | ValidSA$ Spell | TriggerZones$ Battlefield | Execute$ Prize | TriggerDescription$ Text.\n\
 SVar:Prize:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const SPELL: &str = "Name:Test Tide Gift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Tide Barrier\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Tide Lock\nManaCost:0\nTypes:Artifact\nA:AB$ Counter | Cost$ T | TargetType$ Spell | ValidTgts$ Card | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const STIFLE: &str = "Name:Test Tide Whisper\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Tide Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell.";

fn setup(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, CAST, spell, STOP, LOCK, STIFLE, COPY], &[]),
        389,
    );
    sc.turn(P, Step::PrecombatMain);
    for player in [P, Q] {
        sc.library(player, "Forest", 8);
        sc.cards(
            player,
            Hand,
            &["Test Tide Barrier", "Test Tide Whisper", "Test Tide Echo"],
        );
        sc.card(player, Battlefield, "Test Tide Lock");
    }
    sc.card(P, Hand, "Test Tide Gift");
    sc
}

fn hits(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..}if *source==id))
}

#[test]
fn the_effect_controller_and_original_caster_can_each_get_their_own_trigger() {
    for ability in [false, true] {
        let mut sc = setup(SPELL);
        let bell = sc.card(Q, Battlefield, "Test Tide Bell");
        let wrong = sc.card(P, Battlefield, "Test Tide Bell");
        let caster = sc.card(P, Battlefield, "Test Tide Mirror");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(bell)).join(" ");
        assert!(
            text.contains("a spell or ability you control counters a spell"),
            "{text}"
        );
        let text = rules_text(s.st.card_def(caster)).join(" ");
        assert!(text.contains("a spell you cast is countered"), "{text}");
        s.cast("Test Tide Gift").pay().pass();
        if ability {
            s.activate("Test Tide Lock");
        } else {
            s.cast("Test Tide Barrier");
        }
        s.target("Test Tide Gift").pay().pass_all();
        assert!(
            s.find(P, if ability { Exile } else { Graveyard }, "Test Tide Gift")
                .is_some()
        );
        assert_eq!(
            (hits(&s, bell), hits(&s, wrong), hits(&s, caster)),
            (1, 0, 1)
        );
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.st.stack[1].controller, Q);
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, Q));
        let mark = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pick("study", |_, o| *o == OptionDesc::Accept);
            assert_eq!(g.kind(), ChoiceKind::Discard);
            g.respond(Response::Pick(vec![0])).pass_all();
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.player(P).life, 43);
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn a_spell_copy_can_be_countered_but_was_not_cast() {
    let mut sc = setup(SPELL);
    let bell = sc.card(Q, Battlefield, "Test Tide Bell");
    let mirror = sc.card(P, Battlefield, "Test Tide Mirror");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Gift")
        .pay()
        .cast("Test Tide Echo")
        .target("Test Tide Gift")
        .pay()
        .pass_all();
    let copy = s.st.stack.last().unwrap().id;
    assert!(s.st.object(copy).spell_copy);
    s.pass()
        .cast("Test Tide Barrier")
        .target_object(copy)
        .pay()
        .pass_all();
    assert_eq!((hits(&s, bell), hits(&s, mirror)), (1, 0));
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline)
        .pass_all();
    assert_eq!(s.st.player(P).life, 44);
}

#[test]
fn an_unsuccessful_attempt_cannot_trigger_either_ability() {
    let safe=SPELL.replace("Oracle:","R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nOracle:");
    let mut sc = setup(&safe);
    let bell = sc.card(Q, Battlefield, "Test Tide Bell");
    let mirror = sc.card(P, Battlefield, "Test Tide Mirror");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Gift")
        .pay()
        .pass()
        .cast("Test Tide Barrier")
        .target("Test Tide Gift")
        .pay()
        .pass_all();
    assert_eq!((hits(&s, bell), hits(&s, mirror)), (0, 0));
    s.pass_all();
    assert_eq!(s.st.player(P).life, 44);
}

#[test]
fn countering_an_activated_ability_is_a_different_event() {
    let mut sc = setup(SPELL);
    let bell = sc.card(P, Battlefield, "Test Tide Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Gift")
        .pay()
        .pass()
        .activate("Test Tide Lock")
        .target("Test Tide Gift")
        .pay()
        .pass();
    let lock = s.st.stack.last().unwrap().id;
    s.cast("Test Tide Whisper")
        .target_object(lock)
        .pay()
        .pass_all();
    assert_eq!(hits(&s, bell), 0);
    assert_eq!(
        s.count(|e| matches!(e,Event::Countered{object}if *object==lock)),
        1
    );
    s.pass_all();
    assert_eq!(s.st.player(P).life, 44);
}

#[test]
fn unbound_card_cause_and_ability_variants_stay_blocked() {
    for bad in [
        WATCH.replace("SpellAbility.YouCtrl", "Spell.YouCtrl"),
        WATCH.replace("ValidSA$ Spell", "ValidSA$ Activated"),
        WATCH.replace("ValidSA$ Spell | ", ""),
        CAST.replace("Card.wasCastByYou", "Card.YouCtrl"),
        CAST.replace(
            "GainLife | LifeAmount$ 3",
            "ChangeZone | Defined$ TriggeredCard | Origin$ Graveyard | Destination$ Hand",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
