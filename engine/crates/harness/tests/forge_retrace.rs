//! CR 702.81. Retrace adds a separate discard to an ordinary spell.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CALL: &str = "Name:Test Old Call\nManaCost:0\nTypes:Sorcery\nK:Retrace\n\
    A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Retrace";
const HAND: &str = "Name:Test Side Gate\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ Continuous | AffectedZone$ Graveyard | Affected$ Card.nonLand+Permanent+YouOwn | Condition$ PlayerTurn | AddKeyword$ Retrace | Description$ Text.\nOracle:During your turn, nonland permanent cards in your graveyard have retrace.";
const RAT: &str =
    "Name:Test Resin Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/1\nK:Flash\nOracle:Flash";
fn scene(text: &str, p: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[text, RAT, HAND], &[]),
        377,
    );
    for owner in [A, B] {
        sc.library(owner, "Swamp", 10);
    }
    sc.turn(p, Step::PrecombatMain);
    sc
}
fn available(s: &Script, id: ObjectId, alt: bool) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::CastRetrace{card,alt:a,..}if *card==id&&a.is_some()==alt))
}
fn retrace(s: &mut Script, id: ObjectId, alt: bool) {
    s.pick(
        "retrace",
        |_, o| matches!(o,OptionDesc::CastRetrace{card,alt:a,..}if *card==id&&a.is_some()==alt),
    )
    .pay();
    assert_eq!(s.kind(), ChoiceKind::Discard);
}
fn pick(s: &mut Script, id: ObjectId) {
    s.pick(
        "hand cost",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==id),
    );
}
#[test]
fn ordinary_cast_needs_no_discard_and_the_same_spell_can_be_retraced_again() {
    let mut sc = scene(CALL, A);
    let original = sc.card(A, Hand, "Test Old Call");
    let lands = [sc.card(A, Hand, "Forest"), sc.card(A, Hand, "Island")];
    sc.card(A, Hand, "Test Resin Rat");
    let mut s = Script::new(sc.build());
    assert!(s.st.card_def(original).has_keyword(Keyword::Retrace));
    assert!(
        rules_text(s.st.card_def(original))
            .join(" ")
            .contains("Retrace")
    );
    assert!(!available(&s, original, false));
    s.cast("Test Old Call").pass_all();
    for land in lands {
        let id = s.find(A, Graveyard, "Test Old Call").unwrap();
        assert!(!s.can_cast("Test Old Call"));
        retrace(&mut s, id, false);
        assert!(
            s.options()
                .iter()
                .all(|opt| matches!(opt,OptionDesc::Card{card} if lands.contains(card)))
        );
        s.st = load_json(&save_json(&s.st)).unwrap();
        pick(&mut s, land);
        s.pass_all();
    }
    assert_eq!(s.st.player(A).life, 26);
    assert!(s.find(A, Exile, "Test Old Call").is_none());
    let id = s.find(A, Graveyard, "Test Old Call").unwrap();
    assert!(!available(&s, id, false));
    assert!(s.find(A, Graveyard, "Forest").is_some());
    assert!(s.find(A, Graveyard, "Island").is_some());
}
#[test]
fn mana_and_land_are_both_required_and_an_alternative_cost_remains_usable() {
    let text = CALL.replace("ManaCost:0", "ManaCost:G");
    for free in [false, true] {
        let text = if free {
            text.replace("K:Retrace","K:Retrace\nS:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.")
        } else {
            text.clone()
        };
        for mana in [false, true] {
            let mut sc = scene(&text, A);
            let id = sc.card(A, Graveyard, "Test Old Call");
            if mana {
                sc.card(A, Battlefield, "Forest");
            }
            let land = sc.card(A, Hand, "Forest");
            let mut s = Script::new(sc.build());
            assert_eq!(available(&s, id, false), mana);
            assert_eq!(available(&s, id, true), free);
            if mana || free {
                retrace(&mut s, id, free);
                pick(&mut s, land);
                s.pass_all();
                assert_eq!(s.st.player(A).life, 22);
            }
        }
    }
}
#[test]
fn a_second_hand_cost_needs_a_distinct_card() {
    let text = CALL.replace("LifeAmount$ 2", "Cost$ 0 Discard<1/Card> | LifeAmount$ 2");
    for spare in [false, true] {
        let mut sc = scene(&text, A);
        let id = sc.card(A, Graveyard, "Test Old Call");
        let land = sc.card(A, Hand, "Forest");
        let rat = spare.then(|| sc.card(A, Hand, "Test Resin Rat"));
        let mut s = Script::new(sc.build());
        assert_eq!(available(&s, id, false), spare);
        if let Some(rat) = rat {
            retrace(&mut s, id, false);
            pick(&mut s, land);
            assert_eq!(s.kind(), ChoiceKind::Discard);
            assert_eq!(s.options().len(), 1);
            pick(&mut s, rat);
            s.pass_all();
            assert!(s.find(A, Graveyard, "Test Resin Rat").is_some());
            assert!(s.find(A, Graveyard, "Forest").is_some());
        }
    }
}
#[test]
fn separate_flashback_permission_uses_its_own_cost_and_exile_rule() {
    let text = CALL.replace("K:Retrace", "K:Retrace\nK:Flashback:0");
    let mut sc = scene(&text, A);
    let id = sc.card(A, Graveyard, "Test Old Call");
    sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    assert!(available(&s, id, false));
    assert!(!available(&s, id, true));
    s.cast_with("Test Old Call").pass_all();
    assert!(s.find(A, Hand, "Forest").is_some());
    assert!(s.find(A, Exile, "Test Old Call").is_some());
}
#[test]
fn current_grants_respect_turn_owner_card_type_and_zone() {
    for active in [A, B] {
        let mut sc = scene(CALL, active);
        sc.card(A, Battlefield, "Test Side Gate");
        let mine = sc.card(A, Graveyard, "Test Resin Rat");
        let theirs = sc.card(B, Graveyard, "Test Resin Rat");
        let land = sc.card(A, Graveyard, "Island");
        sc.card(A, Hand, "Forest");
        sc.card(B, Hand, "Forest");
        let mut s = Script::new(sc.build());
        if active == B {
            assert!(!available(&s, theirs, false));
            s.pass();
        }
        assert!(!available(&s, theirs, false));
        assert!(!available(&s, land, false));
        assert_eq!(available(&s, mine, false), active == A);
        if active == A {
            let cost = s.find(A, Hand, "Forest").unwrap();
            retrace(&mut s, mine, false);
            pick(&mut s, cost);
            s.pass_all();
            assert!(s.find(A, Battlefield, "Test Resin Rat").is_some());
        }
    }
}

#[test]
fn a_land_cannot_both_supply_mana_from_hand_and_be_discarded() {
    let land = "Name:Test Last Quarry\nManaCost:no cost\nTypes:Land\n\
        A:AB$ Mana | Cost$ ExileFromHand<1/CARDNAME> | Produced$ R | ActivationZone$ Hand | SpellDescription$ Text.\nOracle:Text.";
    let spell = CALL.replace("ManaCost:0", "ManaCost:R");
    for spare in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[&spell, land], &[]),
            377,
        );
        for p in [A, B] {
            sc.library(p, "Swamp", 10);
        }
        sc.turn(A, Step::PrecombatMain);
        let card = sc.card(A, Graveyard, "Test Old Call");
        let source = sc.card(A, Hand, "Test Last Quarry");
        let other = spare.then(|| sc.card(A, Hand, "Swamp"));
        let mut s = Script::new(sc.build());
        assert_eq!(available(&s, card, false), spare);
        if let Some(other) = other {
            s.pick(
                "retrace",
                |_, o| matches!(o,OptionDesc::CastRetrace{card:id,..} if *id==card),
            );
            s.pick(
                "exile for mana",
                |_, o| matches!(o,OptionDesc::ExileForMana{source:id,..} if *id==source),
            )
            .pay();
            assert_eq!(s.kind(), ChoiceKind::Discard);
            pick(&mut s, other);
            s.pass_all();
            assert!(s.find(A, Exile, "Test Last Quarry").is_some());
            assert!(s.find(A, Graveyard, "Swamp").is_some());
        }
    }
}
#[test]
fn retrace_does_not_allow_casting_a_sorcery_during_upkeep() {
    let mut sc = scene(CALL, A);
    sc.turn(A, Step::Upkeep);
    let id = sc.card(A, Graveyard, "Test Old Call");
    sc.card(A, Hand, "Forest");
    let s = Script::new(sc.build());
    assert!(!available(&s, id, false));
}
