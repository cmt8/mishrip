//! D-480. Copy the cards just exiled and allow individual casts during resolution.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SONG: &str = "Test Return Song";
const TEXT: &str = "Name:Test Return Song\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | ValidTgts$ Instant.YouOwn,Sorcery.YouOwn | Origin$ Graveyard | Destination$ Exile | RememberChanged$ True | SubAbility$ Echo | SpellDescription$ Text.\n\
SVar:Echo:DB$ Play | Defined$ Remembered | ValidZone$ Exile | Controller$ You | CopyCard$ True | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | Amount$ All | SubAbility$ Depart\n\
SVar:Depart:DB$ ChangeZone | Defined$ Self | Origin$ Stack | Destination$ Exile | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nK:Overload:1 U\nOracle:Text.";
const FIRST: &str = "Test Reed";
const SECOND: &str = "Test Dew";
const REED: &str = "Name:Test Reed\nManaCost:B\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DEW: &str = "Name:Test Dew\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Stillness\nManaCost:B\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Instant | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Vanish\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TEXT, REED, DEW, COUNTER, REMOVE], &[]),
        480,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Battlefield, &["Island"; 2]);
    sc.card(A, Hand, SONG);
    sc.card(A, Graveyard, "Forest");
    sc.card(B, Graveyard, SECOND);
    sc
}

fn pick_copy(s: &mut Script, name: &str) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let hash = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), hash);
    s.st.check_invariants().unwrap();
    s.pick("a copy",|s,o|matches!(o,OptionDesc::Card{card} if s.st.object(*card).spell_copy && s.name(*card)==name));
}

fn finished(s: &Script, copies: usize, casts: usize) {
    assert_eq!(
        s.count(|e| matches!(e, Event::CopiedInExile { .. })),
        copies
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::SpellCast { player: A, .. })),
        casts
    );
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
    assert!(s.st.stack.is_empty());
    assert!(s.st.objects.values().all(|o| !o.spell_copy));
    assert!(s.find(A, Graveyard, "Forest").is_some());
    assert!(s.find(B, Graveyard, SECOND).is_some());
    s.st.check_invariants().unwrap();
}

#[test]
fn cr_707_12_targeted_cast_uses_only_the_new_exile_and_can_be_declined() {
    for cast in [false, true] {
        let mut sc = setup();
        let other = sc.card(A, Exile, FIRST);
        let target = sc.card(A, Graveyard, FIRST);
        let mut s = Script::new(sc.build());
        s.cast(SONG);
        assert_eq!(s.options().len(), 1);
        s.target_object(target).pay().pass_all();
        let [OptionDesc::Card { card }] = s.options() else {
            panic!("expected one exiled copy")
        };
        assert_ne!(*card, other);
        assert!(s.st.object(*card).spell_copy);
        assert_eq!(s.count(|e|matches!(e,Event::CopiedInExile{original,..} if *original!=other && *original!=target)),1);
        if cast {
            pick_copy(&mut s, FIRST);
            s.pass_all();
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.st.player(A).life, if cast { 41 } else { 40 });
        assert!(s.st.zones.exile.contains(&other));
        assert!(s.find(A, Exile, SONG).is_some());
        assert_eq!(s.st.zones.exile.len(), 3);
        finished(&s, 1, 1 + usize::from(cast));
    }
}

#[test]
fn cr_702_96_overload_may_cast_either_first_then_stop_or_cast_both() {
    for (first, second, both, life) in [
        (SECOND, FIRST, false, 42),
        (FIRST, SECOND, true, 43),
        (SECOND, FIRST, true, 43),
    ] {
        let mut sc = setup();
        sc.cards(A, Graveyard, &[FIRST, SECOND]);
        let mut s = Script::new(sc.build());
        s.cast_with(SONG).pay().pass_all();
        assert_eq!(s.options().len(), 2);
        assert_eq!(s.st.zones.exile.len(), 4);
        pick_copy(&mut s, first);
        assert_eq!(s.options().len(), 1);
        assert_eq!(s.st.player(A).life, 40);
        if both {
            pick_copy(&mut s, second);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert!(s.find(A, Exile, SONG).is_some());
        assert_eq!(s.st.zones.exile.len(), 3);
        assert_eq!(
            s.name(s.st.stack.last().unwrap().id),
            if both { second } else { first }
        );
        s.pass_all();
        if both {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, life);
        finished(&s, 2, 2 + usize::from(both));
    }
}

#[test]
fn cr_608_2g_a_later_copy_can_target_the_spell_just_cast() {
    let mut sc = setup();
    sc.cards(A, Graveyard, &["Test Stillness", SECOND]);
    let mut s = Script::new(sc.build());
    s.cast_with(SONG).pay().pass_all();
    pick_copy(&mut s, SECOND);
    pick_copy(&mut s, "Test Stillness");
    s.target(SECOND).pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.zones.exile.len(), 3);
    finished(&s, 2, 3);
}

#[test]
fn cr_608_2b_a_missing_target_also_stops_self_exile() {
    let mut sc = setup();
    let target = sc.card(A, Graveyard, FIRST);
    sc.card(A, Hand, "Test Vanish");
    let mut s = Script::new(sc.build());
    s.cast(SONG).target_object(target).pay();
    s.cast("Test Vanish")
        .target_object(target)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, SONG).is_some());
    assert!(s.find(A, Exile, FIRST).is_some());
    finished(&s, 0, 2);
}

#[test]
fn cr_702_96b_overload_exiles_itself_even_with_nothing_to_copy() {
    let mut s = Script::new(setup().build());
    s.cast_with(SONG).pay().pass_all();
    assert!(s.find(A, Exile, SONG).is_some());
    finished(&s, 0, 1);
}

#[test]
fn require_the_entire_sequence_and_exact_permissions() {
    assert!(forge_test_blockers(TEXT).is_empty());
    for bad in [
        "Optional$ True",
        "ValidSA$ Spell",
        "CopyCard$ True",
        "WithoutManaCost$ True",
        "Amount$ All",
        "RememberChanged$ True",
        "Defined$ Self",
        "ClearRemembered$ True",
    ] {
        assert!(
            !forge_test_blockers(&TEXT.replace(&format!(" | {bad}"), "")).is_empty(),
            "{bad}"
        );
    }
    for (a, b) in [
        ("Instant.YouOwn", "Instant"),
        ("Origin$ Stack", "Origin$ Exile"),
        ("Amount$ All", "Amount$ All | Shuffle$ True"),
    ] {
        assert!(!forge_test_blockers(&TEXT.replace(a, b)).is_empty(), "{b}");
    }
}

// D-2736. Copy every remaining legal target. Cast each copy if able.
const PAIR: &str = "Test Twin Refrain";
const SONG_PAIR: &str = "Name:Test Twin Refrain\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Instant.YouCtrl,Sorcery.YouCtrl | RememberChanged$ True | SubAbility$ Again\n\
 SVar:Again:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Instant.OppOwn,Sorcery.OppOwn | RememberChanged$ True | SubAbility$ Sing\n\
 SVar:Sing:DB$ Play | Defined$ Remembered | Amount$ All | CopyCard$ True | WithoutManaCost$ True | SubAbility$ Depart\n\
 SVar:Depart:DB$ ChangeZone | Defined$ Self | Origin$ Stack | Destination$ Exile | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const TAX: &str = "Name:Test Verse Tax\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ RaiseCost | Activator$ Opponent | ValidCard$ Card.wasCastFromGraveyard,Card.wasCastFromExile | Type$ Spell | Amount$ 2 | Description$ Text.\nOracle:Text.";
const FEE: &str = "Name:Test Paid Verse\nManaCost:B\nTypes:Sorcery\nA:SP$ GainLife | Cost$ B Sac<1/Creature> | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Song Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";
fn pair() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SONG_PAIR, REED, DEW, REMOVE, COUNTER, TAX, FEE, FOX], &[]),
        2736,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, PAIR);
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn requires_cast(s: &Script, required: bool, n: usize) {
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }),
        "{:?}",
        s.kind()
    );
    assert_eq!(s.options().len(), n);
    assert!(
        matches!(s.decision().prim,engine_core::Primitive::PickN{min,max:1} if min==usize::from(required))
    );
}

#[test]
fn both_cards_required_and_each_copy_cast_in_the_chosen_order() {
    for (mine, theirs) in [(false, true), (true, false), (true, true)] {
        let mut sc = pair();
        if mine {
            sc.card(A, Graveyard, FIRST);
        }
        if theirs {
            sc.card(B, Graveyard, SECOND);
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(PAIR), mine && theirs);
        if mine && theirs {
            let text =
                card_model::describe::rules_text(s.st.card_def(s.find(A, Hand, PAIR).unwrap()))
                    .join(" ");
            assert!(
                text.contains("your graveyard")
                    && text.contains("opponent")
                    && text.contains("Cast the copies if able"),
                "{text}"
            );
            s.cast(PAIR).target(FIRST).target(SECOND).pay().pass_all();
            requires_cast(&s, true, 2);
            assert_eq!(s.count(|e| matches!(e, Event::CopiedInExile { .. })), 2);
            for (one, two, n) in [(FIRST, SECOND, 2), (SECOND, FIRST, 1)] {
                let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
                pick_copy(&mut g, one);
                requires_cast(&g, true, 1);
                pick_copy(&mut g, two);
                assert_eq!(g.st.stack.len(), 2);
                assert!(g.find(A, Exile, PAIR).is_some());
                g.pass_all();
                assert_eq!(g.st.player(A).life, 40 + n);
                g.pass_all();
                assert_eq!(g.st.player(A).life, 43);
                assert!(g.find(A, Exile, FIRST).is_some() && g.find(B, Exile, SECOND).is_some());
                assert!(g.st.objects.values().all(|o| !o.spell_copy));
            }
        }
    }
}

#[test]
fn a_previously_uncastable_copy_can_target_the_other_copy() {
    let mut sc = pair();
    sc.card(A, Graveyard, "Test Stillness");
    sc.card(B, Graveyard, SECOND);
    let mut s = Script::new(sc.build());
    s.cast(PAIR)
        .target("Test Stillness")
        .target(SECOND)
        .pay()
        .pass_all();
    requires_cast(&s, true, 1);
    pick_copy(&mut s, SECOND);
    requires_cast(&s, true, 1);
    pick_copy(&mut s, "Test Stillness");
    s.target(SECOND).pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert!(s.st.stack.is_empty());
}

#[test]
fn one_or_both_graveyard_targets_can_leave_before_resolution() {
    for (mine, theirs) in [(false, true), (true, false), (true, true)] {
        let mut sc = pair();
        let one = sc.card(A, Graveyard, FIRST);
        let two = sc.card(B, Graveyard, SECOND);
        sc.cards(A, Hand, &["Test Vanish"; 2]);
        let mut s = Script::new(sc.build());
        s.cast(PAIR).target_object(one).target_object(two).pay();
        for (remove, id) in [(mine, one), (theirs, two)] {
            if remove {
                s.cast("Test Vanish").target_object(id).pass_all();
            }
        }
        s.pass_all();
        if mine && theirs {
            assert!(s.find(A, Graveyard, PAIR).is_some());
            assert_eq!(s.count(|e| matches!(e, Event::CopiedInExile { .. })), 0);
        } else {
            requires_cast(&s, true, 1);
            pick_copy(&mut s, if mine { SECOND } else { FIRST });
            s.pass_all();
            assert!(s.find(A, Exile, PAIR).is_some());
            assert_eq!(s.st.player(A).life, if mine { 42 } else { 41 });
        }
    }
}

#[test]
fn an_activation_is_optional_but_an_already_funded_tax_is_mandatory() {
    for floated in [true, false] {
        let mut sc = pair();
        sc.card(A, Graveyard, FIRST);
        sc.card(B, Graveyard, SECOND);
        sc.card(B, Battlefield, "Test Verse Tax");
        sc.cards(A, Battlefield, &["Forest"; 4]);
        let mut s = Script::new(sc.build());
        if floated {
            for _ in 0..2 {
                s.tap("Forest", engine_core::mana::ManaType::Green);
            }
        }
        s.cast(PAIR).target(FIRST).target(SECOND).pay().pass_all();
        requires_cast(&s, floated, 2);
        pick_copy(&mut s, FIRST);
        s.pay();
        requires_cast(&s, false, 1);
        s.respond(Response::Pick(Vec::new())).pass_all();
        assert_eq!(s.st.player(A).life, 41);
        assert!(s.st.objects.values().all(|o| !o.spell_copy));
    }
}

#[test]
fn nonmana_costs_remain_required_and_an_impossible_copy_expires() {
    for can_pay in [false, true] {
        let mut sc = pair();
        sc.card(A, Graveyard, "Test Paid Verse");
        sc.card(B, Graveyard, SECOND);
        if can_pay {
            sc.card(A, Battlefield, "Test Song Fox");
        }
        let mut s = Script::new(sc.build());
        s.cast(PAIR)
            .target("Test Paid Verse")
            .target(SECOND)
            .pay()
            .pass_all();
        requires_cast(&s, true, if can_pay { 2 } else { 1 });
        pick_copy(&mut s, SECOND);
        if can_pay {
            requires_cast(&s, true, 1);
            pick_copy(&mut s, "Test Paid Verse");
            s.respond(Response::Pick(vec![0])).pass_all();
            assert!(s.find(A, Graveyard, "Test Song Fox").is_some());
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if can_pay { 45 } else { 42 });
        assert!(s.st.objects.values().all(|o| !o.spell_copy));
    }
}

#[test]
fn reject_mismatched_graveyards_and_unlinked_or_optional_copy_groups() {
    assert!(
        forge_test_blockers(SONG_PAIR).is_empty(),
        "{:?}",
        forge_test_blockers(SONG_PAIR)
    );
    for bad in [
        SONG_PAIR.replace("Instant.OppOwn", "Instant.YouOwn"),
        SONG_PAIR.replace("RememberChanged$ True", "RememberChanged$ False"),
        SONG_PAIR.replace("Amount$ All", "Amount$ 1"),
        SONG_PAIR.replace("CopyCard$ True", "CopyCard$ True | Optional$ True"),
        SONG_PAIR.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
