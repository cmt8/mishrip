//! D-1763. See docs/rules-notes/d1763-suspended-counter-events.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mist Elk";
const ELK: &str = "Name:Test Mist Elk\nManaCost:4\nTypes:Creature Elk\nPT:2/1\nK:Suspend:1:0\n\
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ Opponent | Execute$ Less | TriggerZones$ Exile | IsPresent$ Card.Self+suspended | PresentZone$ Exile | TriggerDescription$ Text.\n\
SVar:Less:DB$ RemoveCounter | Defined$ Self | CounterType$ TIME | CounterNum$ 1\nOracle:Text.";
const FOX: &str = "Name:Test Mist Fox\nManaCost:4\nTypes:Creature Fox\nPT:3/1\nK:Suspend:1:0\n\
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ Opponent | Execute$ More | TriggerZones$ Exile | IsPresent$ Card.suspended+Self | PresentZone$ Exile | OptionalDecider$ TriggeredActivator | TriggerDescription$ Text.\n\
SVar:More:DB$ PutCounter | Defined$ Self | CounterType$ TIME | CounterNum$ 1\nOracle:Text.";
const WOLF: &str = "Name:Test Mist Wolf\nManaCost:4\nTypes:Creature Wolf\nPT:2/4\nK:Suspend:3:0\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | Execute$ Less | TriggerZones$ Exile | IsPresent$ Card.Self+suspended | PresentZone$ Exile | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Less:DB$ RemoveCounter | Defined$ Self | CounterType$ TIME | CounterNum$ 1\nOracle:Text.";
const GAIN: &str = "Name:Test Valley Rain\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MILL: &str = "Name:Test Valley Fall\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Valley Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target spell.";
const ASH: &str = "Name:Test Valley Ash\nManaCost:2\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Away | Description$ Text.\n\
SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ELK, FOX, WOLF, GAIN, MILL, COPY, ASH], &[]),
        1763,
    );
    for p in [A, B] {
        sc.library(p, "Island", 7);
    }
    sc.card(A, Hand, "Test Valley Rain");
    sc.cards(
        B,
        Hand,
        &["Test Valley Rain", "Test Valley Rain", "Test Valley Echo"],
    );
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn suspend(mut sc: Scenario, name: &str) -> (Script, ObjectId) {
    let id = sc.card(A, Hand, name);
    let mut s = Script::new(sc.build());
    s.pick(
        "suspend",
        |_, o| matches!(o,OptionDesc::Suspend{card,..} if *card==id),
    )
    .pay();
    let exiled = s.find(A, Exile, name).unwrap();
    (s, exiled)
}
fn time(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::TIME)
}
#[test]
fn multiple_pending_cast_triggers_stop_removing_after_the_last_counter() {
    for play in [false, true] {
        let mut sc = scene();
        sc.card(A, Exile, NAME);
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        let hand = s.find(A, Hand, NAME).unwrap();
        s.pick(
            "suspend",
            |_, o| matches!(o,OptionDesc::Suspend{card,..} if *card==hand),
        )
        .pay();
        let id = *s.st.zones.exile.last().unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains(
                "an opponent casts a spell, if this card is suspended, remove a time counter"
            ),
            "{text}"
        );
        s.cast("Test Valley Rain");
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all().pass().cast("Test Valley Rain");
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.st.stack[1].controller, A);
        s.cast("Test Valley Rain");
        assert_eq!(s.st.stack.len(), 4);
        s.pass_all();
        assert_eq!(time(&s, id), 0);
        assert_eq!(s.st.stack.len(), 4);
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        if play {
            s.pick("play", |_, o| *o == OptionDesc::Card { card: id })
                .pass_all();
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all().pass_all().pass_all();
        assert!(s.st.stack.is_empty());
        if play {
            let back = s.find(A, Battlefield, NAME).unwrap();
            assert!(chars(&s.st, back).has(Keyword::Haste));
        } else {
            assert_eq!(time(&s, id), 0);
        }
        assert_eq!(s.st.player(B).life, 42);
    }
}
#[test]
fn the_caster_decides_each_addition_and_a_spell_copy_does_not_trigger() {
    let sc = scene();
    let (mut s, id) = suspend(sc, "Test Mist Fox");
    s.pass().cast("Test Valley Rain");
    let original = s.st.stack[0].id;
    s.cast("Test Valley Echo")
        .target_object(original)
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, B));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("add", |_, o| *o == OptionDesc::Accept).pass_all();
        assert_eq!(g.st.stack.len(), 3);
        assert_eq!(time(g, id), 2);
        g.pass_all().pass_all();
        assert_eq!((g.kind(), g.who()), (ChoiceKind::MayAbility, B));
        g.pick("skip", |_, o| *o == OptionDesc::Decline).pass_all();
        assert_eq!(time(g, id), 2);
        assert_eq!(g.st.player(B).life, 42);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_owner_may_remove_once_per_opposing_card_that_arrives() {
    for replace in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Valley Fall");
        if replace {
            sc.card(A, Battlefield, "Test Valley Ash");
        }
        let (mut s, id) = suspend(sc, "Test Mist Wolf");
        s.cast("Test Valley Fall")
            .target_player(B)
            .pass_all()
            .keep_graveyard_order();
        if replace {
            assert!(s.st.stack.is_empty());
            assert_eq!(time(&s, id), 3);
            continue;
        }
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
        s.pick("remove", |_, o| *o == OptionDesc::Accept).pass_all();
        s.pick("skip", |_, o| *o == OptionDesc::Decline);
        assert_eq!(time(&s, id), 2);
    }
}
#[test]
fn incomplete_suspension_and_counter_instructions_do_not_compile() {
    for bad in [
        ELK.replace("K:Suspend:1:0\n", ""),
        ELK.replace("PresentZone$ Exile", "PresentZone$ Hand"),
        ELK.replace("CounterNum$ 1", "CounterNum$ 2"),
        FOX.replace("TriggeredActivator", "You"),
        WOLF.replace("!token+OppOwn", "OppOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
