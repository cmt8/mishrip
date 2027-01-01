//! D-552. See docs/rules-notes/d552-opponent-targets.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::controller_of, player_view, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const WAVE: &str = "Test Fracture";
const TAKE: &str = "Test Requisition";
const HOLD: &str = "Test Chasm";
const SHATTER:&str="Name:Test Fracture
ManaCost:0
Types:Instant
A:SP$ Destroy | ValidTgts$ Artifact.OppCtrl,Creature.OppCtrl | TargetMin$ 0 | TargetMax$ Each | TargetsForEachPlayer$ True | SpellDescription$ Text.
SVar:Each:PlayerCountOpponents$Amount
Oracle:For each opponent, destroy up to one target artifact or creature that player controls.";
const CLAIM:&str="Name:Test Requisition
ManaCost:0
Types:Sorcery
A:SP$ GainControl | ValidTgts$ Permanent.OppCtrl | TargetMin$ Each | TargetMax$ Each | TargetsForEachPlayer$ True | SpellDescription$ Text.
SVar:Each:PlayerCountOpponents$Amount
Oracle:For each opponent, gain control of target permanent that player controls.";
const EXILE:&str="Name:Test Chasm
ManaCost:0
Types:Enchantment
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Hide | TriggerDescription$ Text.
SVar:Hide:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent.nonLand+OppCtrl | TargetMin$ 0 | TargetMax$ Each | TargetsForEachPlayer$ True | Duration$ UntilHostLeavesPlay
SVar:Each:PlayerCountOpponents$Amount
Oracle:When this enchantment enters, for each opponent, exile up to one target nonland permanent that player controls until this enchantment leaves the battlefield.";
const BONES:&str="Name:Test Dredger
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Instant.OppCtrl,Sorcery.OppCtrl | TargetMin$ 0 | TargetMax$ Each | TargetsForEachPlayer$ True | SpellDescription$ Text.
SVar:Each:PlayerCountOpponents$Amount
Oracle:For each opponent, exile up to one target instant or sorcery card from that player's graveyard.";
const BIRD: &str = "Name:Test Finch\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const STONE: &str = "Name:Test Pebble\nManaCost:1\nTypes:Artifact\nOracle:";
const SHADE: &str =
    "Name:Test Kite\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nK:Shroud\nOracle:Shroud";
const REMOVE: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const THEFT: &str = "Name:Test Steal\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Reflect\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
const TAX: &str = "Name:Test Hidden Price\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nS:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<3> | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(
            &[
                SHATTER, CLAIM, EXILE, BIRD, STONE, SHADE, REMOVE, THEFT, COPY, BONES, TAX,
            ],
            &[],
        ),
        552,
    );
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[WAVE, TAKE, HOLD, "Test Break", "Test Reflect"]);
    sc
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
#[test]
fn cr_601_2c_at_most_one_target_per_opponent_and_no_target_for_the_caster() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Finch");
    let one = sc.card(B, Battlefield, "Test Finch");
    let two = sc.card(B, Battlefield, "Test Pebble");
    sc.card(C, Battlefield, "Test Kite");
    let last = sc.card(D, Battlefield, "Test Pebble");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, WAVE).unwrap())).join(" ");
    assert!(
        text.contains("each opponent")
            && text.contains("up to one target")
            && text.contains("that player controls"),
        "{text}"
    );
    s.cast(WAVE);
    assert_eq!(s.options(), [target(one), target(two)]);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1])).is_err());
    assert_eq!(before, s.st.state_hash());
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.options(), [target(last)]);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.target_object(last).pay();
        assert_eq!(
            player_view(&g.st, B).stack[0].targets,
            [Target::Object(last)]
        );
        g.pass_all();
        assert!(!g.st.objects.contains_key(&last));
        assert!(g.st.objects.contains_key(&one) && g.st.objects.contains_key(&two));
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_608_2b_switching_to_a_different_opponent_invalidates_only_that_target() {
    for second in [true, false] {
        let mut sc = setup();
        let first = sc.card(B, Battlefield, "Test Finch");
        let next = sc.card(C, Battlefield, "Test Pebble");
        sc.card(C, Hand, "Test Steal");
        let mut s = Script::new(sc.build());
        s.cast(WAVE).target_object(first);
        if second {
            s.target_object(next);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pay()
            .pass()
            .pass()
            .cast("Test Steal")
            .target_object(first)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(controller_of(&s.st, first), C);
        assert_eq!(s.st.objects.contains_key(&next), !second);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!second)
        );
    }
}
#[test]
fn cr_115_7d_copies_retain_the_chosen_opponents() {
    let mut sc = setup();
    let first = sc.card(B, Battlefield, "Test Finch");
    sc.card(C, Battlefield, "Test Finch");
    let d = sc.card(D, Battlefield, "Test Pebble");
    let alt = sc.card(D, Battlefield, "Test Finch");
    let mut s = Script::new(sc.build());
    s.cast(WAVE)
        .respond(Response::Pick(vec![]))
        .respond(Response::Pick(vec![]))
        .target_object(d)
        .pay();
    let object = s.st.stack[0].id;
    s.cast("Test Reflect")
        .target_object(object)
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { slot: 0, .. }));
    assert!(!s.options().contains(&target(first)));
    s.target_object(alt).pass_all().pass_all();
    assert!(!s.st.objects.contains_key(&d) && !s.st.objects.contains_key(&alt));
}
#[test]
fn cr_608_2_mandatory_group_needs_a_target_for_every_opponent() {
    for enough in [true, false] {
        let mut sc = setup();
        let b = sc.card(B, Battlefield, "Forest");
        let c = sc.card(C, Battlefield, "Test Finch");
        sc.card(D, Battlefield, "Test Kite");
        let d = enough.then(|| sc.card(D, Battlefield, "Test Finch"));
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|g, o| matches!(o,OptionDesc::CastSpell{card} if g.name(*card)==TAKE)),
            enough
        );
        if let Some(d) = d {
            s.cast(TAKE);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
            s.target_object(b)
                .target_object(c)
                .target_object(d)
                .pay()
                .pass_all();
            for id in [b, c, d] {
                assert_eq!(controller_of(&s.st, id), A);
            }
        }
    }
}
#[test]
fn cr_610_3_exile_tracks_the_same_source_for_each_opponent() {
    for early in [true, false] {
        let mut sc = setup();
        let b = sc.card(B, Battlefield, "Test Finch");
        let c = sc.card(C, Battlefield, "Test Pebble");
        let mut s = Script::new(sc.build());
        s.cast(HOLD)
            .pay()
            .pass_all()
            .target_object(b)
            .target_object(c);
        if !early {
            s.pass_all();
            assert_eq!(s.st.zones.exile.len(), 2);
        }
        s.cast("Test Break").target(HOLD).pay().pass_all();
        if early {
            s.pass_all();
        }
        assert!(s.st.zones.exile.is_empty());
        assert_eq!(s.find(B, Battlefield, "Test Finch") == Some(b), early);
        assert!(s.find(C, Battlefield, "Test Pebble").is_some());
    }
}
#[test]
fn cr_601_2c_a_graveyard_card_uses_its_owners_slot() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Dredger");
    sc.card(A, Graveyard, TAKE);
    let one = sc.card(B, Graveyard, TAKE);
    let two = sc.card(B, Graveyard, "Test Break");
    sc.card(C, Graveyard, "Test Finch");
    let last = sc.card(D, Graveyard, "Test Break");
    let mut s = Script::new(sc.build());
    s.cast("Test Dredger");
    assert_eq!(s.options(), [target(one), target(two)]);
    s.target_object(two);
    assert_eq!(s.options(), [target(last)]);
    s.target_object(last).pay().pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.st.objects.contains_key(&one));
}
#[test]
fn other_target_counts_or_relations_remain_blocked() {
    for bad in [
        SHATTER.replace("TargetsForEachPlayer$ True", "TargetsForEachPlayer$ False"),
        SHATTER.replace("PlayerCountOpponents", "PlayerCountPlayers"),
        SHATTER.replace("Creature.OppCtrl", "Creature"),
        SHATTER.replace("TargetMin$ 0", "TargetMin$ 1"),
        SHATTER.replace("TargetsForEachPlayer$ True | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_601_2f_reserves_enough_life_for_later_required_seats() {
    let mut sc = setup();
    sc.life(A, 4);
    sc.card(B, Battlefield, "Test Hidden Price");
    let free = sc.card(B, Battlefield, "Test Pebble");
    let priced = sc.card(C, Battlefield, "Test Hidden Price");
    let last = sc.card(D, Battlefield, "Test Finch");
    let mut s = Script::new(sc.build());
    s.cast(TAKE);
    assert_eq!(s.options(), [target(free)]);
    s.target_object(free)
        .target_object(priced)
        .target_object(last)
        .pay();
    assert_eq!(s.st.player(A).life, 1);
}
#[test]
fn cr_608_2b_no_chosen_targets_means_no_fizzle() {
    let sc = setup();
    let mut s = Script::new(sc.build());
    s.cast(WAVE).pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
}
