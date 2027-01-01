//! D-2135. CR 115.1a, 201.2a, 608.2b and 709.4a.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Echoes of Summer";
const SPELL: &str = "Name:Test Echoes of Summer\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Pump | ValidTgts$ Creature.YouOwn | TgtZone$ Graveyard | SubAbility$ Recover | SpellDescription$ Text.\n\
SVar:Recover:DB$ ChangeZoneAll | Origin$ Graveyard | Destination$ Hand | Defined$ You | ChangeType$ TargetedCard.Self,Card.NotDefinedTargeted+sharesNameWith Targeted\nOracle:Text.";
const FOX: &str = "Name:Test June Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/1\nOracle:";
const MAY: &str = "Name:Test May Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/2\nOracle:";
const AWAY: &str = "Name:Test Winter Chill\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        2135,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::Target {target:Target::Object(t)} if *t==id))
}
#[test]
fn only_the_typed_card_is_targeted_and_only_the_controllers_graveyard_is_searched() {
    let mut sc = scene(&[SPELL, FOX, MAY]);
    let target = sc.card(A, Graveyard, "Test June Fox");
    let other = sc.card(A, Graveyard, "Test June Fox");
    let different = sc.card(A, Graveyard, "Test May Fox");
    let land = sc.card(A, Graveyard, "Island");
    let opposing = sc.card(B, Graveyard, "Test June Fox");
    let live = sc.card(A, Battlefield, "Test June Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("target creature card from your graveyard")
            && text.contains("other cards there with the same name"),
        "{text}"
    );
    s.cast(NAME);
    assert!(offered(&s, other) && offered(&s, different));
    assert!(!offered(&s, land) && !offered(&s, opposing) && !offered(&s, live));
    s.target_object(target);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.zones.hands[A.index()].len(), 2);
        assert!(
            g.st.zones.hands[A.index()]
                .iter()
                .all(|&id| g.name(id) == "Test June Fox")
        );
        assert!(
            g.st.still_there(opposing) && g.st.still_there(live) && g.st.still_there(different)
        );
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn losing_the_target_stops_every_return_but_losing_a_peer_does_not() {
    for miss in [false, true] {
        let mut sc = scene(&[SPELL, FOX, AWAY]);
        let target = sc.card(A, Graveyard, "Test June Fox");
        let other = sc.card(A, Graveyard, "Test June Fox");
        sc.card(A, Hand, "Test Winter Chill");
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .target_object(target)
            .cast("Test Winter Chill")
            .target_object(if miss { target } else { other })
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(!miss));
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(miss)
        );
        assert_eq!(s.st.still_there(other), miss);
    }
}
#[test]
fn one_shared_split_name_works_even_if_the_other_card_is_not_the_target_type() {
    let spell = SPELL.replace("Creature.YouOwn", "Instant.YouOwn");
    let pair = "Name:Test June\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Summer\nManaCost:1\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let peer = pair
        .replace("Test June", "Test July")
        .replace("Types:Instant", "Types:Sorcery");
    let mut sc = scene(&[&spell, pair, &peer]);
    let target = sc.card(A, Graveyard, "Test June // Test Summer");
    let other = sc.card(A, Graveyard, "Test July // Test Summer");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert!(!offered(&s, other));
    s.target_object(target).pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
}

#[test]
fn mixed_zones_owners_and_group_restrictions_stay_blocked() {
    for bad in [
        SPELL.replace("TgtZone$ Graveyard", "TgtZone$ Battlefield"),
        SPELL.replace("Origin$ Graveyard", "Origin$ Battlefield"),
        SPELL.replace("Creature.YouOwn", "Creature"),
        SPELL.replace("Destination$ Hand", "Destination$ Battlefield"),
        SPELL.replace("Defined$ You", "Defined$ Player"),
        SPELL.replace("Card.NotDefinedTargeted", "Creature.NotDefinedTargeted"),
        SPELL.replace("TargetedCard.Self,", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
