//! D-1236. Invented scripts. See docs/rules-notes/d1236-creature-entry-permission.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BELL: &str = "Test Echo Bell";
const RAT: &str = "Test Echo Rat";
const FOX: &str = "Test Echo Fox";
const GRANT: &str = "A:AB$ Effect | Cost$ T | StaticAbilities$ Offer | Triggers$ Change | SpellDescription$ Text.\n\
 SVar:Offer:Mode$ Continuous | AffectedZone$ Graveyard | Affected$ Creature.nonLand+YouOwn | MayPlayLimit$ 1 | MayPlay$ True\n\
 SVar:Change:Mode$ SpellCast | TriggerZones$ Command | ValidActivatingPlayer$ You | ValidSA$ Spell.MayPlaySource | OneOff$ True | Static$ True | Execute$ Stamp\n\
 SVar:Stamp:DB$ Effect | RememberObjects$ TriggeredCard | ReplacementEffects$ Arrive | SubAbility$ Ghost\n\
 SVar:Arrive:Event$ Moved | Destination$ Battlefield | Origin$ Stack | ValidCard$ Card.IsRemembered | ReplacementResult$ Updated | ReplaceWith$ Mark\n\
 SVar:Mark:DB$ PutCounter | Defined$ ReplacedCard | CounterType$ FINALITY | CounterNum$ 1 | ETB$ True | SubAbility$ Clear\n\
 SVar:Clear:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile\n\
 SVar:Ghost:DB$ Animate | Defined$ TriggeredCardLKICopy | Duration$ Permanent | Types$ Spirit";
const TURN: &str = "Name:Test Echo Atlas\nManaCost:2\nTypes:Artifact\n\
 A:AB$ SetState | Cost$ 1 T Discard<1/Hand> | Defined$ Self | Mode$ Transform | SpellDescription$ Text.\n\
 AlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Echo Bay\nManaCost:no cost\nTypes:Land";
const BEAST: &str = "Name:Test Echo Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/1\nOracle:";
const OTHER: &str = "Name:Test Echo Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/1\nOracle:";
const CHECK: &str = "Name:Test Echo Watch\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Creature.Spirit | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ See | TriggerDescription$ Text.\n\
 SVar:See:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const BREAK: &str = "Name:Test Echo Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Echo Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Echo Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
fn bell() -> String {
    format!("Name:{BELL}\nManaCost:3\nTypes:Artifact\n{GRANT}\nOracle:Text.")
}
fn atlas() -> String {
    format!("{TURN}\n{GRANT}\nOracle:Text.")
}
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[&bell(), &atlas(), BEAST, OTHER, CHECK, BREAK, DENY, MIRROR],
            &[],
        ),
        1236,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn available(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast { card, .. } => Some(*card),
            _ => None,
        })
        .collect()
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "from graveyard",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..}if *card==id),
    )
    .pay();
}

#[test]
fn discard_the_entire_hand_as_a_cost_even_when_empty() {
    for cards in [vec![], vec![RAT, FOX]] {
        let mut sc = setup();
        let book = sc.card(A, Battlefield, "Test Echo Atlas");
        sc.card(A, Battlefield, "Island");
        sc.cards(A, Hand, &cards);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(book)).join(" ");
        assert!(text.to_lowercase().contains("discard your hand"), "{text}");
        s.activate("Test Echo Atlas").pay().keep_graveyard_order();
        assert!(s.st.object(book).tapped);
        assert_eq!(s.st.object(book).face, 0);
        for name in cards {
            assert!(s.find(A, Hand, name).is_none());
            assert!(s.find(A, Graveyard, name).is_some());
        }
        s.pass_all();
        assert_eq!(s.st.object(book).face, 1);
        assert!(s.st.object(book).tapped);
    }
}

#[test]
fn a_completed_cast_has_the_extra_type_before_triggers_and_counter_on_entry() {
    let mut sc = setup();
    let source = sc.card(A, Battlefield, BELL);
    sc.card(A, Battlefield, "Test Echo Watch");
    sc.card(A, Hand, "Test Echo Break");
    let rat = sc.card(A, Graveyard, RAT);
    sc.card(B, Graveyard, FOX);
    sc.cards(A, Graveyard, &["Island", "Test Echo Hush"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("one creature spell from your graveyard")
            && text.contains("also a Spirit")
            && text.contains("finality counter"),
        "{text}"
    );
    s.activate(BELL).pass_all();
    assert_eq!(available(&s), [rat]);
    cast(&mut s, rat);
    assert_eq!(s.st.stack.len(), 2);
    let spell = s.st.stack[0].id;
    assert!(chars(&s.st, spell).has_subtype("Spirit"));
    assert_eq!(s.st.object(spell).counters_of(CounterKind::FINALITY), 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let n = s.events.len();
    for game in [&mut s, &mut saved] {
        game.pass_all().pass_all();
        let landed = game.find(A, Battlefield, RAT).unwrap();
        let c = chars(&game.st, landed);
        assert!(c.has_subtype("Spirit") && c.has_subtype("Rat"));
        assert_eq!(game.st.object(landed).counters_of(CounterKind::FINALITY), 1);
        assert_eq!(game.st.player(A).life, 43);
        game.cast("Test Echo Break")
            .target_object(landed)
            .pass_all();
        assert!(game.find(A, Exile, RAT).is_some());
        assert!(available(game).is_empty());
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn casting_another_way_keeps_the_permission_and_a_countered_spell_uses_it() {
    let mut sc = setup();
    let source = sc.card(A, Battlefield, BELL);
    let fox = sc.card(A, Graveyard, FOX);
    sc.cards(A, Hand, &[RAT, "Test Echo Break", "Test Echo Hush"]);
    let mut s = Script::new(sc.build());
    s.activate(BELL)
        .pass_all()
        .cast("Test Echo Break")
        .target_object(source)
        .pass_all();
    s.cast(RAT).pass_all();
    let id = s.find(A, Battlefield, RAT).unwrap();
    assert!(!chars(&s.st, id).has_subtype("Spirit"));
    assert_eq!(s.st.object(id).counters_of(CounterKind::FINALITY), 0);
    assert_eq!(available(&s), [fox]);
    cast(&mut s, fox);
    let spell = s.st.stack[0].id;
    s.cast("Test Echo Hush").target_object(spell).pass_all();
    assert!(s.find(A, Graveyard, FOX).is_some());
    assert!(available(&s).is_empty());
}

#[test]
fn a_copy_grants_an_independent_use_of_the_same_ability() {
    let mut sc = setup();
    sc.card(A, Battlefield, BELL);
    sc.card(A, Hand, "Test Echo Mirror");
    let rat = sc.card(A, Graveyard, RAT);
    let fox = sc.card(A, Graveyard, FOX);
    let mut s = Script::new(sc.build());
    s.activate(BELL);
    let top = s.st.stack[0].id;
    s.cast("Test Echo Mirror")
        .target_object(top)
        .pass_all()
        .pass_all()
        .pass_all();
    for id in [rat, fox] {
        cast(&mut s, id);
        s.pass_all();
    }
    assert_eq!(
        s.count(|e| matches!(e, Event::ZoneCastChosen { player: A, .. })),
        2
    );
    for name in [RAT, FOX] {
        assert_eq!(
            s.st.object(s.find(A, Battlefield, name).unwrap())
                .counters_of(CounterKind::FINALITY),
            1
        );
    }
}

#[test]
fn reject_other_payments_timing_and_replacement_bindings() {
    for bad in [
        atlas().replace("1 T Discard", "1 Discard"),
        atlas().replace("1 T Discard", "T PayLife<1> Discard"),
        atlas().replace("Discard<1/Hand>", "Discard<1/Hand> Discard<0/Hand>"),
        bell().replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        bell().replace("CounterType$ FINALITY", "CounterType$ P1P1"),
        bell().replace("Origin$ Stack", "Origin$ Any"),
        bell().replace("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        bell().replace("OneOff$ True", "OneOff$ False"),
        bell().replace("Types$ Spirit", "Types$ Creature"),
        bell().replace("ValidSA$ Spell.MayPlaySource", "ValidSA$ Spell"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
