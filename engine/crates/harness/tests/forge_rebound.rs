//! D-166: rebound (CR 702.88, 2026-11-06). Invented Forge scripts.
//! Rules in docs/rules-notes/d166-rebound.md.

use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const GIFT: &str = "Name:Test Twice Gift\nManaCost:0\nTypes:Sorcery\nK:Rebound\n\
     A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SKIP: &str = "Name:Test Quiet Bell\nManaCost:1\nTypes:Artifact\n\
    R:Event$ BeginPhase | ActiveZones$ Battlefield | Phase$ Upkeep | Skip$ True | Description$ Players skip their upkeep steps.\nOracle:Players skip their upkeep steps.";
const BREAK: &str = "Name:Test Splinter\nManaCost:G\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const HIT: &str = "Name:Test Twice Blast\nManaCost:0\nTypes:Instant\nK:Rebound\n\
    A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![GIFT, SKIP, BREAK, HIT];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        166,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn advance(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..120 {
        if done(s) {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("never reached step");
}

fn to_step(s: &mut Script, player: PlayerId, step: Step) {
    advance(s, |g| {
        g.st.turn.active == player && g.st.turn.step == step && g.kind() == ChoiceKind::Priority
    });
}

fn exile_gift(s: &mut Script) -> ObjectId {
    s.cast("Test Twice Gift").pay().pass_all();
    assert_eq!(s.st.player(P0).life, 42);
    let card = s.find(P0, Zone::Exile, "Test Twice Gift").unwrap();
    assert_eq!(s.st.delayed.len(), 1);
    let d = &s.st.delayed[0];
    assert_eq!(d.objects, [card]);
    assert_eq!(d.controller, P0);
    assert_eq!(d.source_lki.as_ref().unwrap().name, "Test Twice Gift");
    assert_eq!(player_view(&s.st, P1).delayed[0].objects, [card]);
    card
}
fn take(s: &mut Script, card: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.options(), [OptionDesc::Card { card }]);
    s.respond(Response::Pick(vec![0]));
}

// CR 702.88a–b. The new spell is on the stack and each player can
// respond. It came from exile so it won't rebound again.
#[test]
fn optional_upkeep_cast_once_no_sorcery_timing() {
    let mut sc = scenario(&[]);
    let old = sc.card(P0, Zone::Hand, "Test Twice Gift");
    let mut s = Script::new(sc.build());
    let words = card_model::describe::rules_text(s.st.card_def(old)).join(" ");
    assert!(
        words.contains("Rebound") && words.contains("without paying"),
        "{words}"
    );
    let card = exile_gift(&mut s);
    to_step(&mut s, P1, Step::Upkeep);
    assert_eq!(s.st.delayed.len(), 1);
    to_step(&mut s, P0, Step::Upkeep);
    assert!(s.st.delayed.is_empty());
    let by = s.st.stack[0].id;
    assert_eq!(s.st.stack[0].remembered, [card]);
    s.pass_all();
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        take(g, card);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.stack.len(), 1);
        let new = g.st.stack[0].id;
        assert_eq!(g.st.object(new).arrived.cast.unwrap().from, Zone::Exile);
        assert_eq!(g.count(|e|matches!(e,Event::CastWhileResolving{spell,by:b,free:true} if *spell==new && *b==by)),1);
        g.pass_all();
        assert_eq!(g.st.player(P0).life, 44);
        assert!(g.st.delayed.is_empty());
        assert!(g.find(P0, Zone::Graveyard, "Test Twice Gift").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn skipped_upkeep_waits_decline_is_final() {
    let mut sc = scenario(&[]);
    sc.cards(P0, Zone::Hand, &["Test Twice Gift", "Test Splinter"]);
    sc.card(P0, Zone::Battlefield, "Forest");
    let skip = sc.card(P1, Zone::Battlefield, "Test Quiet Bell");
    let mut s = Script::new(sc.build());
    let card = exile_gift(&mut s);
    to_step(&mut s, P1, Step::End);
    to_step(&mut s, P0, Step::Draw);
    assert_eq!(s.st.delayed.len(), 1);
    s.cast("Test Splinter").target_object(skip).pay().pass_all();
    to_step(&mut s, P0, Step::Upkeep);
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.object(card).zone, Zone::Exile);
    assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
    to_step(&mut s, P1, Step::Upkeep);
    to_step(&mut s, P0, Step::Upkeep);
    assert!(s.st.stack.is_empty());
}

#[test]
fn all_targets_illegal_or_countered_or_cast_from_elsewhere() {
    let stop = "Name:Test Twice Stop\nManaCost:0\nTypes:Instant\n\
        A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
    let die = "Name:Test Twice Snuff\nManaCost:0\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let body = "Name:Test Twice Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/2\nOracle:";
    let other = "Name:Test Twice Elsewhere\nManaCost:0\nTypes:Instant\nK:Rebound\nK:Flashback:0\n\
        A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[stop, die, body, other]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Twice Blast",
            "Test Twice Snuff",
            "Test Twice Gift",
            "Test Twice Stop",
        ],
    );
    let rat = sc.card(P1, Zone::Battlefield, "Test Twice Rat");
    sc.card(P0, Zone::Graveyard, "Test Twice Elsewhere");
    let mut s = Script::new(sc.build());
    s.cast("Test Twice Gift").pay();
    let id = s.st.stack[0].id;
    s.cast("Test Twice Stop").target_object(id).pay().pass_all();
    assert!(s.find(P0, Zone::Graveyard, "Test Twice Gift").is_some());
    s.cast("Test Twice Blast").target_object(rat).pay();
    s.cast("Test Twice Snuff")
        .target_object(rat)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(P0, Zone::Graveyard, "Test Twice Blast").is_some());
    s.cast_with("Test Twice Elsewhere").pay().pass_all();
    assert_eq!(s.st.player(P0).life, 43);
    assert!(s.find(P0, Zone::Exile, "Test Twice Elsewhere").is_some());
    assert!(s.st.delayed.is_empty());
}

#[test]
fn a_second_trip_to_exile_breaks_the_link_even_before_the_trigger_fires() {
    use engine_core::actions::move_object;
    use engine_core::zones::LibraryPosition;
    for in_response in [true, false] {
        let mut sc = scenario(&[]);
        sc.card(P0, Zone::Hand, "Test Twice Gift");
        let mut s = Script::new(sc.build());
        let card = exile_gift(&mut s);
        if in_response {
            to_step(&mut s, P0, Step::Upkeep);
        }
        let gy = move_object(&mut s.st, card, Zone::Graveyard, LibraryPosition::Top, None);
        let new = move_object(&mut s.st, gy, Zone::Exile, LibraryPosition::Top, None);
        if !in_response {
            to_step(&mut s, P0, Step::Upkeep);
        }
        assert_eq!(s.st.stack[0].remembered, [card]);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.object(new).zone, Zone::Exile);
        assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
    }
}

// CR 616.1. Applying an unrelated replacement can exile the same
// card without creating rebound's delayed trigger. Multiple instances
// of rebound only produce a single applicable replacement (702.88c).
#[test]
fn the_replacement_that_actually_exiled_it_matters() {
    let twice = GIFT
        .replace("Twice Gift", "Twice Again")
        .replace("K:Rebound","K:Rebound\nK:Rebound\n\
        R:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Exile | Description$ Text.\n\
        SVar:Exile:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard");
    for rebound in [true, false] {
        let mut sc = scenario(&[&twice]);
        sc.card(P0, Zone::Hand, "Test Twice Again");
        let mut s = Script::new(sc.build());
        s.cast("Test Twice Again").pay();
        let spell = s.st.stack[0].id;
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.who(), P0);
        assert_eq!(s.options().len(), 2);
        s.pick(
            "replacement",
            |g,o|matches!(o,OptionDesc::Replacement{source,ability,..} if *source==spell && matches!(g.st.catalog.ability(*ability), card_model::AbilityDef::Rebound{..})==rebound),
        );
        assert!(s.find(P0, Zone::Exile, "Test Twice Again").is_some());
        assert_eq!(s.st.delayed.len(), usize::from(rebound));
    }
}

#[test]
fn copies_were_not_cast_and_a_copied_trigger_can_only_cast_that_card_once() {
    let copy = "Name:Test Twice Mirror\nManaCost:0\nTypes:Instant\n\
        A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
    let prism = "Name:Test Twice Prism\nManaCost:0\nTypes:Artifact\n\
        A:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\n\
        Oracle:Copy target triggered ability you control. You may choose new targets for the copy.";
    let mut sc = scenario(&[copy, prism]);
    sc.card(P0, Zone::Battlefield, "Test Twice Prism");
    sc.cards(P0, Zone::Hand, &["Test Twice Gift", "Test Twice Mirror"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Twice Gift").pay();
    let id = s.st.stack[0].id;
    s.cast("Test Twice Mirror")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.delayed.is_empty());
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 44);
    let card = s.st.delayed[0].objects[0];
    to_step(&mut s, P0, Step::Upkeep);
    let trigger = s.st.stack[0].id;
    s.activate("Test Twice Prism")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    take(&mut s, card);
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(P0).life, 46);
}

#[test]
fn only_a_legal_new_cast_is_offered_and_additional_costs_are_paid_again() {
    let card = "Name:Test Twice Bargain\nManaCost:G\nTypes:Sorcery\nK:Rebound\n\
        A:SP$ GainLife | Cost$ G Sac<1/Creature> | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let body = "Name:Test Twice Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/2\nOracle:";
    for enough in [true, false] {
        let mut sc = scenario(&[card, body]);
        let land = sc.card(P0, Zone::Battlefield, "Forest");
        sc.cards(
            P0,
            Zone::Battlefield,
            if enough {
                &["Test Twice Rat"; 2]
            } else {
                &["Test Twice Rat"]
            },
        );
        sc.card(P0, Zone::Hand, "Test Twice Bargain");
        let mut s = Script::new(sc.build());
        s.cast("Test Twice Bargain").pay();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        s.respond(Response::Pick(vec![0])).pass_all();
        let card = s.st.delayed[0].objects[0];
        to_step(&mut s, P0, Step::Upkeep);
        s.pass_all();
        if enough {
            take(&mut s, card);
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            s.respond(Response::Pick(vec![0])).pass_all();
            assert!(!s.st.object(land).tapped);
            assert_eq!(s.st.player(P0).life, 44);
        } else {
            assert_eq!(s.st.player(P0).life, 42);
            assert_eq!(s.st.object(card).zone, Zone::Exile);
        }
        assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}

#[test]
fn x_is_zero_and_the_cast_needs_new_targets() {
    let card = "Name:Test Twice Spark\nManaCost:X G\nTypes:Instant\nK:Rebound\n\
        A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ X | SpellDescription$ Text.\n\
        SVar:X:Count$xPaid\nOracle:Text.";
    let mut sc = scenario(&[card]);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 3]);
    sc.card(P0, Zone::Hand, "Test Twice Spark");
    let mut s = Script::new(sc.build());
    s.cast("Test Twice Spark")
        .x(2)
        .target_player(P1)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(P1).life, 38);
    let card = s.st.delayed[0].objects[0];
    to_step(&mut s, P0, Step::Upkeep);
    s.pass_all();
    take(&mut s, card);
    s.target_player(P0);
    assert_eq!(s.st.stack[0].x, 0);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 40);
    assert!(s.st.delayed.is_empty());
}

#[test]
fn unsupported_keyword_shapes_stay_blocked() {
    for script in [
        GIFT.replace("K:Rebound","K:Rebound:1"),
        GIFT.replace("K:Rebound","K:Rebound:"),
        "Name:Test Twice Pebble\nManaCost:0\nTypes:Artifact\nK:Rebound\nOracle:Text.".into(),
        "Name:Test Twice Rock\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | AddKeyword$ Rebound | Affected$ Creature.YouCtrl | Description$ Text.\nOracle:Text.".into(),
    ] { assert!(!forge_test_blockers(&script).is_empty(),"accepted {script}"); }
}

#[test]
fn no_legal_targets_when_the_trigger_resolves_leaves_the_card_in_exile() {
    let body = "Name:Test Twice Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/2\nOracle:";
    let mut sc = scenario(&[body]);
    let rat = sc.card(P1, Zone::Battlefield, "Test Twice Rat");
    sc.card(P0, Zone::Hand, "Test Twice Blast");
    let mut s = Script::new(sc.build());
    s.cast("Test Twice Blast")
        .target_object(rat)
        .pay()
        .pass_all();
    assert!(s.find(P1, Zone::Graveyard, "Test Twice Rat").is_some());
    let card = s.st.delayed[0].objects[0];
    to_step(&mut s, P0, Step::Upkeep);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
    assert_eq!(s.st.object(card).zone, Zone::Exile);
}

// The spell itself tracks a different exiled card in its effect.
#[test]
fn blink_and_rebound_keep_their_exile_objects_separate() {
    let blink = "Name:Test Twice Shimmer\nManaCost:0\nTypes:Instant\nK:Rebound\n\
        A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | SubAbility$ DBReturn | SpellDescription$ Text.\n\
        SVar:DBReturn:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ DBCleanup\n\
        SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile target creature you control, then return that card to the battlefield under its owner's control.";
    let body = "Name:Test Twice Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/2\nOracle:";
    let mut sc = scenario(&[blink, body]);
    let a = sc.card(P0, Zone::Battlefield, "Test Twice Rat");
    sc.card(P0, Zone::Hand, "Test Twice Shimmer");
    let mut s = Script::new(sc.build());
    s.cast("Test Twice Shimmer")
        .target_object(a)
        .pay()
        .pass_all();
    let b = s.find(P0, Zone::Battlefield, "Test Twice Rat").unwrap();
    assert_ne!(a, b);
    let card = s.find(P0, Zone::Exile, "Test Twice Shimmer").unwrap();
    to_step(&mut s, P0, Step::Upkeep);
    s.pass_all();
    take(&mut s, card);
    s.target_object(b).pass_all();
    let c = s.find(P0, Zone::Battlefield, "Test Twice Rat").unwrap();
    assert_ne!(b, c);
    assert!(s.find(P0, Zone::Graveyard, "Test Twice Shimmer").is_some());
}

// D-1528. The caster can recover an instant or sorcery only when
// the specific resolving-spell replacement exiled the physical card.
const WARDEN: &str = "Name:Test Courier\nManaCost:3\nTypes:Creature Bird\nPT:2/4\n\
 T:Mode$ SpellCast | ValidCard$ Instant.YouCtrl,Sorcery.YouCtrl | ValidActivatingPlayer$ You | TargetsValid$ Creature.YouCtrl+inZoneBattlefield | Execute$ Watch | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Watch:DB$ Effect | ReplacementEffects$ Instead | RememberObjects$ TriggeredCard | ConditionDefined$ TriggeredCard | ConditionPresent$ Card.inZoneStack | ExileOnMoved$ Stack\n\
 SVar:Instead:Event$ Moved | ValidCard$ Card.IsRemembered+YouOwn | Origin$ Stack | Destination$ Graveyard | Fizzle$ False | ReplaceWith$ Hold | Description$ Text.\n\
 SVar:Hold:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ Stack | Destination$ Exile | RememberChanged$ True | SubAbility$ Wait\n\
 SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Back | RememberObjects$ Remembered | TriggerDescription$ Text.\n\
 SVar:Back:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Exile | Destination$ Hand\n\
 Oracle:Whenever you cast an instant or sorcery spell that targets a creature you control, exile that card instead of putting it into your graveyard as it resolves. If you do, return it to your hand at the beginning of the next end step.";
const RUNNER: &str = "Name:Test Courier Runner\nManaCost:2\nTypes:Creature Bird\nPT:2/4\nOracle:";
const STOPPER: &str = "Name:Test Courier Trap\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const STRIKE: &str = "Name:Test Courier Sting\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Courier Net\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn courier() -> Script {
    let mut sc = scenario(&[WARDEN, RUNNER, STOPPER, STRIKE, KILL]);
    sc.turn(P0, Step::PostcombatMain);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Courier", "Test Courier Runner"],
    );
    sc.card(P1, Zone::Battlefield, "Test Courier Runner");
    sc.cards(P0, Zone::Hand, &["Test Courier Sting", "Test Twice Blast"]);
    sc.cards(P1, Zone::Hand, &["Test Courier Trap", "Test Courier Net"]);
    Script::new(sc.build())
}
fn sting(s: &mut Script) {
    let target = s
        .find(P0, Zone::Battlefield, "Test Courier Runner")
        .unwrap();
    s.cast("Test Courier Sting").target_object(target);
    assert_eq!(s.st.stack.len(), 2);
}
#[test]
fn cr_603_7_recover_the_exiled_spell_even_after_the_source_dies() {
    let mut s = courier();
    let text = card_model::describe::rules_text(
        s.st.card_def(s.find(P0, Zone::Battlefield, "Test Courier").unwrap()),
    )
    .join(" ");
    assert!(
        text.contains("as it resolves")
            && text.contains("your hand at the beginning of the next end step"),
        "{text}"
    );
    sting(&mut s);
    s.pass()
        .cast("Test Courier Net")
        .target("Test Courier")
        .pass_all()
        .pass_all();
    assert!(s.find(P0, Zone::Graveyard, "Test Courier").is_some());
    let mut r = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut r] {
        g.pass_all();
        let id = g.find(P0, Zone::Exile, "Test Courier Sting").unwrap();
        assert_eq!(g.st.delayed.len(), 1);
        assert_eq!(g.st.delayed[0].objects, [id]);
        g.st = harness::load_json(&harness::save_json(&g.st)).unwrap();
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(g.find(P0, Zone::Hand, "Test Courier Sting").is_some());
        assert!(g.st.delayed.is_empty());
    }
    assert_eq!(s.st.state_hash(), r.st.state_hash());
}
#[test]
fn cr_608_2b_countered_and_illegal_spells_never_return() {
    for early in [true, false] {
        for counter in [true, false] {
            let mut s = courier();
            sting(&mut s);
            if !early {
                s.pass_all();
            }
            s.pass();
            if counter {
                s.cast("Test Courier Trap").target("Test Courier Sting");
            } else {
                let id = s
                    .find(P0, Zone::Battlefield, "Test Courier Runner")
                    .unwrap();
                s.cast("Test Courier Net").target_object(id);
            }
            s.pass_all();
            for _ in 0..2 {
                if !s.st.stack.is_empty() {
                    s.pass_all();
                }
            }
            assert!(s.st.stack.is_empty());
            assert!(s.st.delayed.is_empty());
            assert!(s.find(P0, Zone::Graveyard, "Test Courier Sting").is_some());
        }
    }
}
#[test]
fn cr_616_1_same_destination_does_not_give_both_delayed_triggers() {
    for rebound in [true, false] {
        let mut s = courier();
        s.cast("Test Twice Blast")
            .target("Test Courier")
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.options().len(), 2);
        s.pick("exile",|g,o| if rebound {matches!(o,OptionDesc::Replacement{ability,..} if matches!(g.st.catalog.ability(*ability),card_model::AbilityDef::Rebound{..}))} else {matches!(o,OptionDesc::Lasting{..})});
        assert_eq!(s.st.delayed.len(), 1);
        assert!(s.find(P0, Zone::Exile, "Test Twice Blast").is_some());
        s.pass_all();
        assert_eq!(s.st.stack.len(), usize::from(!rebound));
        if !rebound {
            s.pass_all();
        }
        assert_eq!(
            s.find(P0, Zone::Hand, "Test Twice Blast").is_some(),
            !rebound
        );
    }
}
#[test]
fn only_casting_at_a_creature_you_control_qualifies() {
    let mut s = courier();
    let id = s
        .find(P1, Zone::Battlefield, "Test Courier Runner")
        .unwrap();
    s.cast("Test Courier Sting").target_object(id);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.delayed.is_empty());
    assert!(s.find(P0, Zone::Graveyard, "Test Courier Sting").is_some());
}
#[test]
fn unsupported_spell_replacement_or_return_conditions_are_blocked() {
    assert!(
        forge_test_blockers(WARDEN).is_empty(),
        "{:?}",
        forge_test_blockers(WARDEN)
    );
    for bad in [
        WARDEN.replace("+YouOwn", ""),
        WARDEN.replace("Fizzle$ False", "Fizzle$ True"),
        WARDEN.replace("Destination$ Hand", "Destination$ Battlefield"),
        WARDEN.replace("End of Turn", "Upkeep"),
        WARDEN.replace(
            "ConditionPresent$ Card.inZoneStack",
            "ConditionPresent$ Card.inZoneHand",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_702_34_recover_a_flashback_spell_only_if_couriers_replacement_wins() {
    for courier in [true, false] {
        let charged = STRIKE.replace("A:SP$", "K:Flashback:0\nA:SP$");
        let mut sc = scenario(&[WARDEN, &charged]);
        sc.turn(P0, Step::PostcombatMain);
        sc.card(P0, Zone::Battlefield, "Test Courier");
        sc.card(P0, Zone::Graveyard, "Test Courier Sting");
        let mut s = Script::new(sc.build());
        s.cast_with("Test Courier Sting")
            .target("Test Courier")
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.options().len(), 2);
        s.pick("exile", |_, o| {
            matches!(o, OptionDesc::Lasting { .. }) == courier
        });
        assert!(s.find(P0, Zone::Exile, "Test Courier Sting").is_some());
        assert_eq!(s.st.delayed.len(), usize::from(courier));
        if courier {
            s.pass_all().pass_all();
            assert!(s.find(P0, Zone::Hand, "Test Courier Sting").is_some());
        }
    }
}
