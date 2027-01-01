//! D-372. Copy effects lasting until cleanup. Synthetic scripts only.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LENS: &str = "Name:Test Brief Lens\nManaCost:0\nTypes:Artifact\n\
A:AB$ Clone | Cost$ 0 | ValidTgts$ Artifact,Creature,Enchantment,Land | Duration$ UntilEndOfTurn | SpellDescription$ Text.\nOracle:Text.";
const SHORE: &str = "Name:Test Past Shore\nManaCost:no cost\nTypes:Land\n\
A:AB$ Clone | Cost$ 0 | ValidTgts$ Permanent.YouOwn | TgtZone$ Graveyard | Duration$ UntilEndOfTurn | Activation$ Delirium | SpellDescription$ Text.\nOracle:Text.";
const FLASH: &str = "Name:Test Brief Image\nManaCost:0\nTypes:Artifact\n\
K:ETBReplacement:Copy:Borrow:Optional\n\
SVar:Borrow:DB$ Clone | Choices$ Creature | AddKeywords$ Haste | Duration$ UntilEndOfTurn | SpellDescription$ Text.\nOracle:Text.";
const LAST: &str = "Name:Test Lasting Lens\nManaCost:0\nTypes:Artifact\n\
A:AB$ Clone | Cost$ 0 | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Sky Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/3\nK:etbCounter:P1P1:1\nOracle:Text.";
const WRAP: &str = "Name:Test Soft Wrap\nManaCost:0\nTypes:Enchantment\nOracle:Text.";
const BREAK: &str = "Name:Test Broken Lens\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Unwrite\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[LENS, SHORE, FLASH, LAST, BEAR, WRAP, BREAK, REMOVE], &[]),
        372,
    );
    sc.turn(A, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn copy(s: &mut Script, object: ObjectId, target: ObjectId) {
    s.pick(
        "copy",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==object),
    )
    .target_object(target)
    .pay();
}
fn name(s: &Script, id: ObjectId) -> String {
    chars(&s.st, id).name
}
fn through_cleanup(s: &mut Script) {
    for _ in 0..50 {
        if s.st.turn.active == B {
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    panic!("turn never ended");
}
#[test]
fn multiple_resolutions_restore_the_original_permanent_once() {
    let mut sc = scene();
    let lens = sc.card(A, Zone::Battlefield, "Test Brief Lens");
    sc.tapped(lens);
    sc.counters(lens, CounterKind::PlusOne, 2);
    let bear = sc.card(B, Zone::Battlefield, "Test Sky Bear");
    let land = sc.card(B, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(lens)).join(" ");
    assert!(text.contains("until end of turn"), "{text}");
    copy(&mut s, lens, bear);
    copy(&mut s, lens, land);
    s.pass_all();
    assert_eq!(name(&s, lens), "Forest");
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(name(&s, lens), "Test Sky Bear");
    assert_eq!(chars(&s.st, lens).power, Some(4), "no entry counter");
    assert!(
        player_view(&s.st, B)
            .battlefield
            .iter()
            .find(|o| o.id == lens)
            .unwrap()
            .copy_until_cleanup
    );
    through_cleanup(&mut s);
    assert_eq!(name(&s, lens), "Test Brief Lens");
    assert!(s.st.object(lens).tapped);
    assert_eq!(s.st.object(lens).counters_of(CounterKind::PlusOne), 2);
    assert!(s.st.temporary_copies.is_empty());
    assert_eq!(
        s.count(|e| matches!(e,Event::CopyEffectEnded{object} if *object==lens)),
        1
    );
}
#[test]
fn an_underlying_permanent_copy_returns_but_later_permanent_copies_win() {
    for permanent_first in [false, true] {
        let mut sc = scene();
        let original = sc.card(A, Zone::Battlefield, "Test Lasting Lens");
        let temporary = sc.card(A, Zone::Battlefield, "Test Brief Lens");
        let bear = sc.card(B, Zone::Battlefield, "Test Sky Bear");
        let mut s = Script::new(sc.build());
        let (object, model) = if permanent_first {
            (original, temporary)
        } else {
            (temporary, original)
        };
        copy(&mut s, object, model);
        s.pass_all();
        copy(&mut s, object, bear);
        s.pass_all();
        assert_eq!(name(&s, object), "Test Sky Bear");
        through_cleanup(&mut s);
        assert_eq!(
            name(&s, object),
            if permanent_first {
                "Test Brief Lens"
            } else {
                "Test Sky Bear"
            }
        );
    }
}
#[test]
fn an_entry_copy_gets_haste_and_its_own_counter_but_its_duration_is_not_copied() {
    let mut sc = scene();
    sc.turn(A, Step::PostcombatMain);
    let bear = sc.card(B, Zone::Battlefield, "Test Sky Bear");
    sc.card(A, Zone::Hand, "Test Brief Image");
    let lens = sc.card(A, Zone::Battlefield, "Test Lasting Lens");
    let mut s = Script::new(sc.build());
    s.cast("Test Brief Image").pass_all();
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: bear });
    let entered = s.find(A, Zone::Battlefield, "Test Brief Image").unwrap();
    assert!(chars(&s.st, entered).keywords.contains(&Keyword::Haste));
    assert_eq!(s.st.object(entered).counters_of(CounterKind::PlusOne), 1);
    copy(&mut s, lens, entered);
    s.pass_all();
    through_cleanup(&mut s);
    assert_eq!(name(&s, entered), "Test Brief Image");
    assert!(!chars(&s.st, entered).keywords.contains(&Keyword::Haste));
    assert_eq!(s.st.object(entered).counters_of(CounterKind::PlusOne), 1);
    assert_eq!(name(&s, lens), "Test Sky Bear");
    assert!(chars(&s.st, lens).keywords.contains(&Keyword::Haste));
    assert_eq!(s.st.object(lens).counters_of(CounterKind::PlusOne), 0);
}
#[test]
fn graveyard_models_require_delirium_ownership_and_a_legal_permanent_at_resolution() {
    for remove in [false, true] {
        let mut sc = scene();
        let shore = sc.card(A, Zone::Battlefield, "Test Past Shore");
        let bear = sc.card(A, Zone::Graveyard, "Test Sky Bear");
        let other = sc.card(B, Zone::Graveyard, "Test Sky Bear");
        let spell = sc.card(A, Zone::Graveyard, "Test Broken Lens");
        sc.cards(A, Zone::Graveyard, &["Test Brief Lens", "Test Soft Wrap"]);
        sc.card(B, Zone::Hand, "Test Unwrite");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(shore)).join(" ");
        assert!(
            text.contains("permanent card from your graveyard")
                && text.contains("until end of turn"),
            "{text}"
        );
        s.activate("Test Past Shore");
        for id in [other, spell] {
            assert!(!s.has(|_,o|matches!(o,OptionDesc::Target{target: engine_core::stack::Target::Object(x)}if *x==id)));
        }
        s.target_object(bear);
        if remove {
            s.pass().cast("Test Unwrite").target_object(bear).pass_all();
        }
        s.pass_all();
        assert_eq!(
            name(&s, shore),
            if remove {
                "Test Past Shore"
            } else {
                "Test Sky Bear"
            }
        );
        through_cleanup(&mut s);
        assert_eq!(name(&s, shore), "Test Past Shore");
    }
}
#[test]
fn entry_declined_and_delirium_missing_do_not_create_temporary_effects() {
    let mut sc = scene();
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Zone::Battlefield, "Test Past Shore");
    sc.card(A, Zone::Graveyard, "Test Sky Bear");
    sc.card(A, Zone::Hand, "Test Brief Image");
    sc.card(B, Zone::Battlefield, "Test Sky Bear");
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    s.cast("Test Brief Image").pass_all();
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(s.st.temporary_copies.is_empty());
}
#[test]
fn departing_early_ends_the_link() {
    let mut sc = scene();
    let lens = sc.card(A, Zone::Battlefield, "Test Brief Lens");
    let bear = sc.card(B, Zone::Battlefield, "Test Sky Bear");
    sc.card(A, Zone::Hand, "Test Broken Lens");
    let mut s = Script::new(sc.build());
    copy(&mut s, lens, bear);
    s.pass_all();
    s.cast("Test Broken Lens").target_object(lens).pass_all();
    assert!(s.st.temporary_copies.is_empty());
    through_cleanup(&mut s);
    assert!(s.find(A, Zone::Graveyard, "Test Brief Lens").is_some());
}
#[test]
fn unrelated_durations_and_targets_are_rejected() {
    for bad in [
        FLASH.replace("UntilEndOfTurn", "UntilYourNextTurn"),
        LENS.replace("UntilEndOfTurn", "UntilTargetedUntaps"),
        SHORE.replace("Graveyard", "Exile"),
        SHORE.replace("Permanent.YouOwn", "Card"),
        SHORE.replace("UntilEndOfTurn", "Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
