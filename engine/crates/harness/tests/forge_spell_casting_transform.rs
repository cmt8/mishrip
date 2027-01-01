//! D-1393. See docs/rules-notes/d1393-spell-casting-transform.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, step,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mist Adept";
const BACK: &str = "Test Mist Prodigy";
const CARD: &str = r#"Name:Test Mist Adept
ManaCost:U
Types:Creature Wizard
PT:1/2
S:Mode$ ReduceCost | ValidCard$ Instant,Sorcery | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.
T:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | PlayerTurn$ True | Execute$ Toss | TriggerDescription$ Text.
SVar:Toss:DB$ FlipCoin | WinSubAbility$ Shift | LoseSubAbility$ Hurt
SVar:Hurt:DB$ DealDamage | Defined$ You | NumDmg$ 3
SVar:Shift:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | Optional$ True | SubAbility$ Back
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | ForgetOtherRemembered$ True | SubAbility$ Reset
SVar:Reset:DB$ Cleanup | ClearRemembered$ True
AlternateMode:DoubleFaced
Oracle:Whenever you cast an instant or sorcery spell during your turn, flip a coin. If you win, you may exile this creature. If you do, return it to the battlefield transformed under its owner's control.

ALTERNATE

Name:Test Mist Prodigy
ManaCost:no cost
Colors:blue
Types:Legendary Planeswalker Mist
Loyalty:3
K:etbCounter:LOYALTY:X:no Condition:CARDNAME enters with additional loyalty counters on it.
A:AB$ Effect | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | StaticAbilities$ Discount | Duration$ UntilYourNextTurn | SpellDescription$ Text.
SVar:Discount:Mode$ ReduceCost | ValidCard$ Instant,Sorcery | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.
A:AB$ DealDamage | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | ValidTgts$ Any | NumDmg$ 2 | TargetMin$ 1 | TargetMax$ 2 | DividedAsYouChoose$ 2 | SubAbility$ Read | SpellDescription$ Text.
SVar:Read:DB$ Draw | ConditionPresent$ Permanent.Blue+YouCtrl+Other
A:AB$ Dig | Cost$ SubCounter<4/LOYALTY> | Planeswalker$ True | Ultimate$ True | Defined$ You | DigNum$ 5 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Study | SpellDescription$ Text.
SVar:Study:DB$ Effect | StaticAbilities$ Free | EffectOwner$ You | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ End
SVar:Free:Mode$ Continuous | MayPlay$ True | MayPlayWithoutManaCost$ True | Affected$ Card.Instant+IsRemembered,Card.Sorcery+IsRemembered | AffectedZone$ Exile | Description$ Text.
SVar:End:DB$ Cleanup | ClearRemembered$ True
SVar:X:Count$ThisTurnCast_Instant.YouCtrl,Sorcery.YouCtrl
Oracle:This planeswalker enters with additional loyalty for each instant and sorcery spell you've cast this turn.\n[+1]: Text.\n[−2]: Divide damage.\n[−4]: Exile five cards. You may cast instant and sorcery spells from among those cards this turn without paying their mana costs."#;
const ONE: &str = "Name:Test Rain\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Thunder\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const MODAL: &str = "Name:Test Cloud\nManaCost:3\nTypes:Artifact\nAlternateMode:Modal\nOracle:\nALTERNATE\nName:Test Sky\nManaCost:7\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const CREATURE: &str = "Name:Test Lynx\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
const BLUE: &str = "Name:Test Drake\nManaCost:U\nTypes:Creature Drake\nPT:2/2\nOracle:";
const REMOVE: &str = "Name:Test Long Night\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DISCOUNT: &str = "Name:Test Steamworks\nManaCost:0\nTypes:Artifact\nA:AB$ Effect | Cost$ T | StaticAbilities$ Discount | SubAbility$ Life | SpellDescription$ Text.\nSVar:Discount:Mode$ ReduceCost | ValidCard$ Artifact,Instant,Sorcery | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nSVar:Life:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[CARD, ONE, TWO, MODAL, CREATURE, BLUE, REMOVE, DISCOUNT],
            &[],
        ),
        1393,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn toss(s: &mut Script, win: bool) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::CallCoin);
    let heads = step(&mut s.st.clone(), Response::Pick(vec![0]))
        .unwrap()
        .truth
        .iter()
        .any(|e| matches!(e, Event::CoinFlipped { heads: true, .. }));
    s.respond(Response::Pick(vec![usize::from(heads != win)]));
}
fn flip(mut sc: Scenario) -> (Script, ObjectId) {
    let front = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Rain");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(front)).join(" ");
    assert!(
        words.contains("transformed under its owner's control"),
        "{words}"
    );
    s.cast("Test Rain").pay();
    toss(&mut s, true);
    s.pick("exile", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.respond(Response::Pick(vec![0]));
    let id = s.find(A, Battlefield, BACK).unwrap();
    assert_ne!(id, front);
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 4);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)));
    s.pass_all();
    (s, id)
}
fn activate(s: &mut Script, id: ObjectId, slot: usize) {
    let opts: Vec<_> = s
        .options()
        .iter()
        .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
        .cloned()
        .collect();
    assert_eq!(opts.len(), 3, "{opts:?}");
    s.pick("loyalty", |_, o| *o == opts[slot]);
}
fn upkeep(s: &mut Script, p: PlayerId) {
    for _ in 0..100 {
        if s.st.turn.active == p
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missed upkeep")
}
#[test]
fn the_flip_is_optional_and_later_triggers_do_not_follow_the_new_object() {
    for win in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, NAME);
        sc.cards(A, Hand, &["Test Rain"; 3]);
        let mut s = Script::new(sc.build());
        s.cast("Test Rain").pay();
        toss(&mut s, true);
        s.pick("stay", |_, o| *o == OptionDesc::Decline).pass_all();
        assert!(s.find(A, Battlefield, NAME).is_some());
        for _ in 0..2 {
            s.cast("Test Rain").pay();
        }
        toss(&mut s, true);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("exile", |_, o| *o == OptionDesc::Accept);
            assert_eq!(g.kind(), ChoiceKind::ChooseReplacement);
            g.respond(Response::Pick(vec![1]));
            let id = g.find(A, Battlefield, BACK).unwrap();
            assert_eq!(g.st.object(id).counters_of(CounterKind::LOYALTY), 6);
            g.pass_all();
            toss(g, win);
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(g.st.player(A).life, if win { 42 } else { 39 });
            assert_eq!(g.find(A, Battlefield, BACK), Some(id));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_return_uses_its_owners_history_and_requires_a_transforming_card() {
    let single = format!(
        "{}Oracle:Text.",
        CARD.split_once("AlternateMode:").unwrap().0
    );
    for double in [true, false] {
        let card = if double { CARD } else { &single };
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[card, ONE], &[]),
            1393,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 4);
        }
        let id = sc.card(B, Battlefield, NAME);
        let borrowed = sc.st.objects.get_mut(&id).unwrap();
        borrowed.controller = A;
        borrowed.last_controller = A;
        sc.card(A, Hand, "Test Rain");
        let mut s = Script::new(sc.build());
        s.cast("Test Rain").pay();
        toss(&mut s, true);
        s.pick("exile", |_, o| *o == OptionDesc::Accept);
        if double {
            if s.kind() == ChoiceKind::ChooseReplacement {
                assert_eq!(s.who(), B);
                s.respond(Response::Pick(vec![0]));
            }
            let id = s.find(B, Battlefield, BACK).unwrap();
            assert_eq!(engine_core::layers::controller_of(&s.st, id), B);
            assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 3);
        } else {
            assert!(s.find(B, Exile, NAME).is_some());
            assert!(s.st.zones.battlefield.is_empty());
        }
    }
}
#[test]
fn until_next_turn_outlives_the_source_and_only_applies_to_its_controllers_spells() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &["Test Rain", "Test Thunder", "Test Lynx", "Test Long Night"],
    );
    sc.card(B, Hand, "Test Rain");
    let (mut s, id) = flip(sc);
    assert!(!s.can_cast("Test Rain"));
    activate(&mut s, id, 0);
    s.pass_all()
        .cast("Test Long Night")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(s.can_cast("Test Rain"));
    assert!(!s.can_cast("Test Thunder"));
    assert!(!s.can_cast("Test Lynx"));
    upkeep(&mut s, B);
    assert!(!s.can_cast("Test Rain"));
    s.pass();
    assert!(s.can_cast("Test Rain"));
    upkeep(&mut s, A);
    assert!(!s.can_cast("Test Rain"));
}
#[test]
fn the_free_cast_permission_uses_the_proposed_face_and_ordinary_timing() {
    let mut sc = scene();
    sc.cards(
        A,
        Library,
        &[
            "Test Cloud",
            "Test Rain",
            "Test Thunder",
            "Test Lynx",
            "Forest",
        ],
    );
    let unrelated = sc.card(A, Exile, "Test Rain");
    let (mut s, id) = flip(sc);
    activate(&mut s, id, 2);
    s.pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.zones.exile.len(), 6);
    assert!(s.can_cast_with("Test Thunder"));
    assert!(s.can_cast_with("Test Rain"));
    assert!(!s.can_cast("Test Rain"));
    assert!(!s.can_cast_with("Test Lynx"));
    assert!(!s.can_cast_with("Test Cloud"));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })
        || matches!(o,OptionDesc::CastWith{card,..} if *card==unrelated)));
    s.cast_with("Test Sky").pay();
    assert!(!s.can_cast_with("Test Thunder"));
    s.pass_all().cast_with("Test Thunder").pay().pass_all();
    assert_eq!(s.st.player(A).life, 48);
    upkeep(&mut s, B);
    s.pass();
    assert!(!s.can_cast_with("Test Rain"));
}
#[test]
fn divided_damage_is_not_reassigned_and_the_draw_needs_another_blue_permanent() {
    for blue in [true, false] {
        for only in [false, true] {
            let mut sc = scene();
            if blue {
                sc.card(A, Battlefield, "Test Drake");
            }
            let target = sc.card(B, Battlefield, "Test Lynx");
            sc.card(A, Hand, "Test Long Night");
            let (mut s, id) = flip(sc);
            activate(&mut s, id, 1);
            s.target_object(target);
            if only {
                s.respond(Response::Pick(vec![]));
            } else {
                s.target_player(B);
            }
            if matches!(s.kind(), ChoiceKind::Divide { .. }) {
                s.respond(Response::Allocate(if only { vec![2] } else { vec![1, 1] }));
            }
            s.cast("Test Long Night")
                .target_object(target)
                .pay()
                .pass_all()
                .pass_all();
            assert_eq!(s.st.player(B).life, if only { 40 } else { 39 });
            assert_eq!(s.st.player(A).drawn_this_turn, u32::from(blue && !only));
        }
    }
}
#[test]
fn cumulative_type_reductions_and_following_instructions_last_only_this_turn() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Steamworks"; 3]);
    sc.cards(
        A,
        Hand,
        &["Test Thunder", "Test Cloud", "Test Lynx", "Test Rain"],
    );
    let mut s = Script::new(sc.build());
    for n in 1..=3 {
        s.activate("Test Steamworks").pay().pass_all();
        assert_eq!(s.st.player(A).life, 40 + 2 * n);
        assert_eq!(s.can_cast("Test Cloud"), n >= 3);
        assert_eq!(s.can_cast("Test Thunder"), n >= 2);
        assert!(!s.can_cast("Test Lynx"));
    }
    s.cast("Test Cloud").pay().pass_all();
    upkeep(&mut s, B);
    s.pass();
    assert!(!s.can_cast("Test Rain"));
}
#[test]
fn unsupported_prices_and_different_returns_stay_blocked() {
    for bad in [
        CARD.replace("Transformed$ True", "Transformed$ False"),
        CARD.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        CARD.replace("Card.Instant+IsRemembered", "Card.Artifact+IsRemembered"),
        DISCOUNT.replace("Amount$ 1", "Amount$ X"),
        DISCOUNT.replace("Activator$ You", "Activator$ Opponent"),
        DISCOUNT.replace("Type$ Spell", "Type$ Ability"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
