//! D-292. A skipped optional target must not absorb the next choice.
//! See docs/rules-notes/d292-target-gaps.md. Invented scripts only.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    stack::Target, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BLUE: &str = "Name:Test Blue Hare\nManaCost:U\nTypes:Creature Rabbit\nPT:2/3\nOracle:";
const RED: &str = "Name:Test Red Hare\nManaCost:R\nTypes:Creature Rabbit\nPT:1/3\nOracle:";
const TAP: &str = "Name:Test Diverge\nManaCost:0\nTypes:Instant\n\
    A:SP$ Tap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2 | SubAbility$ Hit | SpellDescription$ Text.\n\
    SVar:Hit:DB$ DealDamage | ValidTgts$ Player | NumDmg$ 3\nOracle:Text.";
const BOTH: &str = "Name:Test Diverge\nManaCost:0\nTypes:Instant\n\
    A:SP$ Tap | ValidTgts$ Creature | TargetMin$ 0 | SubAbility$ Untap | SpellDescription$ Text.\n\
    SVar:Untap:DB$ Untap | ValidTgts$ Creature | TargetMin$ 0 | SubAbility$ More\n\
    SVar:More:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const MIRROR: &str = "Name:Test Prism Wheel\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
const REMOVE: &str = "Name:Test Send Away\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn setup(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[card, BLUE, RED, MIRROR, REMOVE], &[]),
        292,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Zone::Hand, "Test Diverge");
    sc
}
fn skip(s: &mut Script) {
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s.respond(Response::Pick(vec![]));
}

#[test]
fn the_later_target_keeps_its_slot_even_if_no_creatures_exist() {
    for n in 0..=2 {
        let mut sc = setup(TAP);
        for _ in 0..n {
            sc.card(B, Zone::Battlefield, "Test Blue Hare");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Diverge");
        if n != 0 {
            skip(&mut s);
        }
        assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 2 });
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.target_player(C);
        let view = player_view(&s.st, B);
        assert_eq!(view.stack[0].target_slots, [(0, 2)]);
        assert_eq!(view.stack[0].targets, [Target::Player(C)]);
        assert_eq!(
            s.count(
                |e| matches!(e,Event::TargetsChosen{targets,..} if targets==&[Target::Player(C)])
            ),
            1
        );
        s.pass_all();
        assert_eq!(s.st.player(C).life, 17);
    }
}

#[test]
fn a_partial_group_excludes_duplicates_only_within_the_group() {
    let spell = TAP.replace(
        "DealDamage | ValidTgts$ Player | NumDmg$ 3",
        "Untap | ValidTgts$ Creature",
    );
    let mut sc = setup(&spell);
    let id = sc.card(A, Zone::Battlefield, "Test Blue Hare");
    sc.card(B, Zone::Battlefield, "Test Red Hare");
    let mut s = Script::new(sc.build());
    s.cast("Test Diverge").target_object(id);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id)));
    skip(&mut s);
    s.target_object(id);
    let so = &s.st.stack[0];
    assert_eq!(so.all_targets().count(), 2);
    assert_eq!(
        player_view(&s.st, A).stack[0].target_slots,
        [(0, 0), (0, 2)]
    );
    s.pass_all();
    assert!(!s.st.object(id).tapped);
}

#[test]
fn no_chosen_target_differs_from_no_remaining_legal_target() {
    for choose in [false, true] {
        let mut sc = setup(BOTH);
        let id = sc.card(A, Zone::Battlefield, "Test Blue Hare");
        sc.card(A, Zone::Hand, "Test Send Away");
        let mut s = Script::new(sc.build());
        s.cast("Test Diverge");
        skip(&mut s);
        if choose {
            s.target_object(id);
            s.cast("Test Send Away").target_object(id).pass_all();
        } else {
            skip(&mut s);
            assert_eq!(s.st.stack[0].all_targets().count(), 0);
        }
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(choose)
        );
        assert_eq!(s.st.player(A).life, if choose { 20 } else { 22 });
    }
}

#[test]
fn a_copy_cannot_choose_a_skipped_slot_or_use_the_wrong_filter() {
    let mut sc = setup(TAP);
    sc.card(A, Zone::Battlefield, "Test Blue Hare");
    sc.card(A, Zone::Hand, "Test Prism Wheel");
    let mut s = Script::new(sc.build());
    s.cast("Test Diverge");
    skip(&mut s);
    s.target_player(B)
        .cast("Test Prism Wheel")
        .target("Test Diverge")
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { slot: 0, .. }));
    assert!(s.options().iter().all(|o| matches!(
        o,
        OptionDesc::Target {
            target: Target::Player(_)
        }
    )));
    s.target_player(C);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(player_view(&s.st, A).stack[1].target_slots, [(0, 2)]);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 17);
    assert_eq!(s.st.player(C).life, 17);
}

#[test]
fn only_the_divided_group_receives_shares() {
    let split=TAP.replace("ValidTgts$ Player | NumDmg$ 3","ValidTgts$ Player | TargetMin$ 1 | TargetMax$ 2 | NumDmg$ 3 | DividedAsYouChoose$ 3 | SubAbility$ Extra")
       .replace("Oracle:Text.","SVar:Extra:DB$ GainLife | ValidTgts$ Player | LifeAmount$ 2\nOracle:Text.");
    for two in [false, true] {
        let mut sc = setup(&split);
        sc.card(A, Zone::Battlefield, "Test Blue Hare");
        let mut s = Script::new(sc.build());
        s.cast("Test Diverge");
        skip(&mut s);
        s.target_player(B);
        if two {
            s.target_player(C);
        } else {
            skip(&mut s);
        }
        s.target_player(A);
        if two {
            assert!(matches!(s.kind(), ChoiceKind::Divide { .. }));
            s.respond(Response::Allocate(vec![1, 2]));
        }
        let view = player_view(&s.st, C);
        assert_eq!(
            view.stack[0].shares,
            if two { vec![1, 2, 0] } else { vec![3, 0] }
        );
        s.pass_all();
        assert_eq!(s.st.player(B).life, if two { 19 } else { 17 });
        assert_eq!(s.st.player(C).life, if two { 18 } else { 20 });
        assert_eq!(s.st.player(A).life, 22);
    }
}

#[test]
fn a_later_target_can_fulfill_a_required_discount() {
    let text=BOTH.replace("ManaCost:0","ManaCost:2\nS:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | EffectZone$ All | Amount$ 2 | ValidTarget$ Creature.Blue");
    let mut sc = setup(&text);
    let id = sc.card(A, Zone::Battlefield, "Test Blue Hare");
    sc.tapped(id);
    sc.card(A, Zone::Battlefield, "Test Red Hare");
    let mut s = Script::new(sc.build());
    s.cast("Test Diverge");
    skip(&mut s);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 1);
    s.target_object(id).pass_all();
    assert!(!s.st.object(id).tapped);
    assert_eq!(s.st.player(A).life, 22);
}

#[test]
fn equal_size_groups_describe_and_use_their_own_choices() {
    let spell = TAP.replace(
        "DealDamage | ValidTgts$ Player | NumDmg$ 3",
        "Draw | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ 2 | NumCards$ 1",
    );
    let mut sc = setup(&spell);
    let id = sc.card(A, Zone::Battlefield, "Test Blue Hare");
    sc.card(B, Zone::Battlefield, "Test Red Hare");
    let mut s = Script::new(sc.build());
    let card = s.find(A, Zone::Hand, "Test Diverge").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("up to two target creatures") && text.contains("up to two target players"),
        "{text}"
    );
    s.cast("Test Diverge").target_object(id);
    skip(&mut s);
    s.target_player(B).target_player(C);
    assert_eq!(
        player_view(&s.st, B).stack[0].target_slots,
        [(0, 0), (0, 2), (0, 3)]
    );
    s.pass_all();
    assert!(s.st.object(id).tapped);
    for p in [B, C] {
        assert!(s.find(p, Zone::Hand, "Forest").is_some());
    }
}

#[test]
fn graveyard_slots_survive_an_earlier_target_leaving_in_response() {
    const SPELL: &str = "Name:Test Diverge\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | TargetMin$ 0 | TargetMax$ 2 | Origin$ Graveyard | Destination$ Hand | SubAbility$ Rise | SpellDescription$ Text.\n\
        SVar:Rise:DB$ ChangeZone | ValidTgts$ Land.YouOwn | TargetMin$ 0 | TargetMax$ 2 | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True\nOracle:Text.";
    const EXILE: &str = "Name:Test Sweep\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[SPELL, EXILE, BLUE, RED], &[]),
        292,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Zone::Hand, &["Test Diverge", "Test Sweep"]);
    sc.cards(
        A,
        Zone::Graveyard,
        &["Test Blue Hare", "Test Red Hare", "Forest"],
    );
    let mut s = Script::new(sc.build());
    let card = s.find(A, Zone::Hand, "Test Diverge").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("target creature cards") && text.contains("target land cards"),
        "{text}"
    );
    s.cast("Test Diverge").target("Test Blue Hare");
    skip(&mut s);
    s.target("Forest");
    s.cast("Test Sweep")
        .target("Test Blue Hare")
        .pass_all()
        .pass_all();
    assert!(s.find(A, Zone::Exile, "Test Blue Hare").is_some());
    assert!(s.find(A, Zone::Graveyard, "Test Red Hare").is_some());
    let land = s.find(A, Zone::Battlefield, "Forest").unwrap();
    assert!(s.st.object(land).tapped);
}
