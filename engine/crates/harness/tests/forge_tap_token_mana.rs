//! D-1304. Announce and pay a token tap independent of the outer spell.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive,
    mana::ManaType::{Blue, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Garden Keeper";
const KEEPER:&str="Name:Test Garden Keeper
ManaCost:2 G
Types:Creature Elf
PT:2/3
A:AB$ Mana | Cost$ T PayLife<2> tapXType<X/Card.token/token> | Produced$ Combo Any | Amount$ X | SpellDescription$ Text.
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Gift | TriggerDescription$ Text.
SVar:Gift:DB$ CopyPermanent | ValidTgts$ Permanent.token+YouCtrl | NumCopies$ Bonus
SVar:X:Count$xPaid
SVar:Bonus:Targeted$Valid Squirrel/Plus.1
Oracle:At the beginning of your end step, create a copy of target token you control. If that token is a Squirrel, create two copies instead.";
const FRIEND: &str = "Name:Test Friend\nManaCost:1\nTypes:Creature Squirrel\nPT:1/1\nOracle:";
const STONE: &str = "Name:Test Pebble\nManaCost:0\nTypes:Artifact\nOracle:";
const SPELL: &str = "Name:Test Wind\nManaCost:U R\nTypes:Creature Bird\nPT:3/3\nOracle:";
const TAX: &str = "Name:Test Windmill\nManaCost:0\nTypes:Artifact\nA:AB$ GainLife | Cost$ U R tapXType<1/Card.token/token> | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
fn token(sc: &mut Scenario, p: PlayerId, name: &str) -> ObjectId {
    let id = sc.card(p, Battlefield, name);
    sc.st.objects.get_mut(&id).unwrap().is_token = true;
    id
}
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KEEPER, FRIEND, STONE, SPELL, TAX], &[]),
        1304,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Wind");
    let keeper = sc.card(A, Battlefield, NAME);
    (sc, keeper)
}
fn tap(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    s.pick("token", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn choose_untapped_tokens_and_pay_life_once_after_restore() {
    let (mut sc, k) = scene();
    let first = token(&mut sc, A, "Test Friend");
    sc.sick(first);
    let other = token(&mut sc, A, "Test Pebble");
    let used = token(&mut sc, A, "Test Pebble");
    sc.st.objects.get_mut(&used).unwrap().tapped = true;
    sc.card(A, Battlefield, "Test Pebble");
    token(&mut sc, B, "Test Pebble");
    let mut s = Script::new(sc.build());
    let desc = rules_text(s.st.card_def(k)).join(" ");
    assert!(
        desc.contains("X") && desc.contains("token") && desc.contains("Squirrel"),
        "{desc}"
    );
    s.tap(NAME, Blue);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    s.x(2);
    assert_eq!(s.options().len(), 2);
    tap(&mut s, first);
    assert_eq!(s.options(), [OptionDesc::Card { card: other }]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        tap(g, other);
        g.pick("second color", |_, o| *o == OptionDesc::Mana { mana: Red });
        assert_eq!(g.st.player(A).life, 38);
        for id in [k, first, other] {
            assert!(g.st.object(id).tapped);
        }
        assert_eq!(g.st.player(A).mana_pool.amounts[Blue.index()], 1);
        assert_eq!(g.st.player(A).mana_pool.amounts[Red.index()], 1);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn zero_still_pays_for_the_activation_and_the_source_cannot_tap_twice() {
    let (mut sc, k) = scene();
    sc.st.objects.get_mut(&k).unwrap().is_token = true;
    let token = token(&mut sc, A, "Test Pebble");
    let mut s = Script::new(sc.build());
    s.tap(NAME, Blue);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
    s.x(0);
    assert!(s.st.object(k).tapped);
    assert!(!s.st.object(token).tapped);
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
}
#[test]
fn nested_choices_preserve_both_colors_and_reserve_outer_taps() {
    for n in 1..=3 {
        let (mut sc, _) = scene();
        sc.card(A, Battlefield, "Test Windmill");
        let ids: Vec<_> = (0..n).map(|_| token(&mut sc, A, "Test Friend")).collect();
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Wind"), n >= 2);
        assert_eq!(s.has(|s,o|matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)=="Test Windmill")),n>=3);
        if n == 1 {
            continue;
        }
        if n == 2 {
            s.cast("Test Wind");
        } else {
            s.activate("Test Windmill");
        }
        assert_eq!(s.options().len(), 2);
        s.tap(NAME, Blue);
        assert_eq!(s.options(), [OptionDesc::AnnounceX { value: 2 }]);
        s.x(2);
        tap(&mut s, ids[0]);
        tap(&mut s, ids[1]);
        s.pay();
        if n == 3 {
            tap(&mut s, ids[2]);
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if n == 3 { 43 } else { 38 });
        if n == 2 {
            assert!(s.find(A, Battlefield, "Test Wind").is_some());
        }
        s.st.check_invariants().unwrap();
    }
}
#[test]
fn fixed_life_is_required_independently_of_tappable_tokens() {
    let (mut sc, _) = scene();
    sc.life(A, 1);
    for _ in 0..3 {
        token(&mut sc, A, "Test Friend");
    }
    let s = Script::new(sc.build());
    assert!(!s.can_cast("Test Wind"));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::TapForMana { .. })));
}
#[test]
fn one_copy_normally_and_two_copies_when_the_target_is_a_squirrel() {
    for (name, n) in [("Test Friend", 2), ("Test Pebble", 1)] {
        let (mut sc, _) = scene();
        let id = token(&mut sc, A, name);
        token(&mut sc, B, name);
        sc.card(A, Battlefield, name);
        sc.turn(A, Step::PostcombatMain);
        let mut s = Script::new(sc.build());
        for _ in 0..6 {
            if s.kind() != ChoiceKind::Priority {
                break;
            }
            s.pass();
        }
        assert_eq!(s.options().len(), 1);
        s.target_object(id).pass_all();
        assert_eq!(s.st.zones.battlefield.len(), 4 + n);
    }
}
#[test]
fn mismatched_quantities_abilities_and_selectors_stay_blocked() {
    for bad in [
        KEEPER.replace("T PayLife", "PayLife"),
        KEEPER.replace("X/Card.token", "X/Card"),
        KEEPER.replace("Amount$ X", "Amount$ 2"),
        KEEPER.replace("Count$xPaid", "Count$Valid Creature"),
        KEEPER.replace("Combo Any", "Any"),
        KEEPER.replace("/Plus.1", "/Plus.2"),
        KEEPER.replace("Squirrel/", "Squirrel+YouCtrl/"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_zero_yield_activation_is_still_available_without_tokens() {
    let (sc, k) = scene();
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Wind"));
    s.activate(NAME);
    assert!(s.st.object(k).tapped);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert_eq!(s.st.player(A).life, 38);
}
#[test]
fn the_outer_activation_can_reserve_its_only_remaining_token() {
    let (mut sc, _) = scene();
    let source = token(&mut sc, A, "Test Windmill");
    let a = token(&mut sc, A, "Test Friend");
    let b = token(&mut sc, A, "Test Friend");
    let mut s = Script::new(sc.build());
    s.activate("Test Windmill").tap(NAME, Red);
    assert_eq!(s.options(), [OptionDesc::AnnounceX { value: 2 }]);
    s.x(2);
    tap(&mut s, a);
    tap(&mut s, b);
    s.pay();
    assert_eq!(s.options(), [OptionDesc::Card { card: source }]);
    tap(&mut s, source);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
}
