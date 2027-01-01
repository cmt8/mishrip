//! D-2375. See docs/rules-notes/d2375-surveil-return.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ice Scholar";
const GUIDE:&str="Name:Test Ice Scholar
ManaCost:1 U U
Types:Legendary Planeswalker Jace
Loyalty:3
A:AB$ Surveil | Cost$ AddCounter<1/LOYALTY> | Amount$ 1 | RememberMoved$ True | Planeswalker$ True | SubAbility$ Fetch | SpellDescription$ Text.
SVar:Fetch:DB$ ChangeZoneAll | Origin$ Graveyard | Destination$ Hand | ChangeType$ Card.nonCreature+nonLand+IsRemembered | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
A:AB$ Mana | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Produced$ U | Amount$ 1 | RestrictValid$ Spell.nonCreature | SpellDescription$ Text.
A:AB$ Tap | Cost$ SubCounter<X/LOYALTY> | ValidTgts$ Artifact,Creature | Planeswalker$ True | SubAbility$ Mark | SpellDescription$ Text.
SVar:Mark:DB$ PutCounter | Defined$ Targeted | CounterType$ STUN | CounterNum$ X
SVar:X:Count$xPaid
A:AB$ Effect | Cost$ SubCounter<6/LOYALTY> | Planeswalker$ True | Ultimate$ True | Name$ Emblem — Test Ice Scholar | Triggers$ Read | Duration$ Permanent | SpellDescription$ Text.
SVar:Read:Mode$ SpellCast | ValidActivatingPlayer$ You | Execute$ Draw | TriggerDescription$ Text.
SVar:Draw:DB$ Draw
Oracle:Text.";
const BONUS: &str = "Name:Test Ice Lens\nManaCost:1\nTypes:Enchantment\nS:Mode$ SurveilNum | Num$ 2 | ValidPlayer$ You | Optional$ True | Description$ Text.\nOracle:You may look at an additional two cards each time you surveil.";
const SNOW: &str = "Name:Test Ice Storm\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Ice Bird\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nOracle:";
const ASH: &str = "Name:Test Ice Ember\nManaCost:0\nTypes:Artifact\nR:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Ash | Description$ Text.\nSVar:Ash:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn setup(loyalty: u32) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, BONUS, SNOW, BIRD, ASH], &[]),
        2375,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 7);
    let guide = sc.card(A, Battlefield, NAME);
    sc.counters(guide, CounterKind::LOYALTY, loyalty);
    (sc, guide)
}
fn ability(s: &mut Script, walker: ObjectId, index: u16) {
    s.pick("loyalty", |_, o| {
        matches!(o,OptionDesc::ActivateAbility{source,ability}
        if *source==walker && ability.index==index)
    });
}
#[test]
fn take_only_an_actual_qualifying_arrival_and_leave_previous_cards_alone() {
    for (card, send, to) in [
        ("Test Ice Storm", true, Hand),
        ("Test Ice Storm", false, Library),
        ("Forest", true, Graveyard),
        ("Test Ice Bird", true, Graveyard),
        ("Test Ice Ember", true, Exile),
    ] {
        let (mut sc, guide) = setup(3);
        let earlier = sc.card(A, Graveyard, "Test Ice Lens");
        sc.card(A, Library, card);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(guide)).join(" ");
        assert!(
            text.contains("graveyard this way") && text.contains("to your hand"),
            "{text}"
        );
        ability(&mut s, guide, 1);
        assert_eq!(s.st.object(guide).counters_of(CounterKind::LOYALTY), 4);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::SurveilGraveyard);
        let other = player_view(&s.st, B);
        assert!(other.decision.is_none() && other.revealed.is_empty());
        s.respond(Response::Pick(if send { vec![0] } else { vec![] }));
        assert!(s.find(A, to, card).is_some(), "{card} should reach {to:?}");
        assert_eq!(s.st.object(earlier).zone, Graveyard);
    }
}
#[test]
fn an_expanded_surveil_recovers_each_match_in_one_instruction_after_reload() {
    let (mut sc, guide) = setup(3);
    sc.card(A, Battlefield, "Test Ice Lens");
    sc.cards(
        A,
        Library,
        &["Test Ice Storm", "Test Ice Bird", "Test Ice Lens"],
    );
    let mut s = Script::new(sc.build());
    ability(&mut s, guide, 1);
    s.pass_all()
        .pick("look at more", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.options().len(), 3);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0, 1, 2]))
            .keep_graveyard_order();
        assert_eq!(g.st.zones.list(Hand, A).len(), 2);
        assert_eq!(g.st.zones.list(Graveyard, A).len(), 1);
        assert!(g.find(A, Graveyard, "Test Ice Bird").is_some());
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::Surveilled {
                    count: 3,
                    graveyard: 3,
                    ..
                }
            )),
            1
        );
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn loyalty_that_adds_mana_uses_the_stack_and_its_restriction_is_enforced() {
    let (mut sc, guide) = setup(3);
    sc.cards(A, Hand, &["Test Ice Bird", "Test Ice Storm"]);
    let mut s = Script::new(sc.build());
    ability(&mut s, guide, 2);
    assert_eq!(s.st.stack.len(), 1);
    assert!(!s.can_cast("Test Ice Storm"));
    s.pass_all();
    assert!(s.can_cast("Test Ice Storm"));
    assert!(!s.can_cast("Test Ice Bird"));
    s.cast("Test Ice Storm").pay().pass_all();
    assert_eq!(s.st.player(A).life, 43);
}
#[test]
fn a_paid_x_stuns_the_target_even_when_the_walker_leaves() {
    let (mut sc, guide) = setup(3);
    let target = sc.card(B, Battlefield, "Test Ice Bird");
    let mut s = Script::new(sc.build());
    ability(&mut s, guide, 3);
    s.x(3).target_object(target).pass_all();
    assert!(s.st.object(target).tapped);
    assert_eq!(s.st.object(target).counters_of(CounterKind::STUN), 3);
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn emblem_uses_spell_cast_events_after_the_walker_leaves() {
    let (mut sc, guide) = setup(6);
    sc.library(A, "Forest", 2);
    sc.card(A, Hand, "Test Ice Ember");
    let mut s = Script::new(sc.build());
    ability(&mut s, guide, 4);
    s.pass_all().cast("Test Ice Ember");
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.find(A, Hand, "Forest").is_some());
}
#[test]
fn malformed_link_or_cleanup_stays_blocked() {
    for (from, to) in [
        ("RememberMoved$ True", "RememberMoved$ False"),
        ("+IsRemembered", ""),
        ("+IsRemembered", "+IsRemembered,Artifact"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("Origin$ Graveyard", "Origin$ Library"),
    ] {
        let bad = GUIDE.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
