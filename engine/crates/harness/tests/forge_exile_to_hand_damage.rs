//! D-2474. CR 113.7a, 120.3, 120.8, 121.5, 202.3e and 406.2.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, events::DamageTarget, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const NAME: &str = "Test Night Guide";
const SOURCE:&str="Name:Test Night Guide
ManaCost:0
Types:Creature Wizard
PT:2/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Begin | TriggerDescription$ Text.
SVar:Begin:DB$ Repeat | RepeatDefined$ Remembered | RepeatSubAbility$ Reset | RepeatCompare$ EQ1 | RepeatPresent$ Card.cmcGE4 | SubAbility$ Hit
SVar:Reset:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Search
SVar:Search:DB$ DigUntil | Valid$ Card.nonLand | FoundDestination$ Exile | RememberFound$ True | ImprintFound$ True | RevealedDestination$ Exile | SubAbility$ Take
SVar:Take:DB$ ChangeZone | Defined$ Remembered | Destination$ Hand | Origin$ Exile
SVar:Hit:DB$ DealDamage | Defined$ You | NumDmg$ Imprinted$Amount | SubAbility$ End
SVar:End:DB$ Cleanup | ClearImprinted$ True | ClearRemembered$ True
Oracle:Exile until you find a nonland card and put it into your hand. Repeat for mana value 4 or greater. This creature deals 1 damage to you for each card put into your hand this way.";
const HIGH: &str = "Test High";
const LOW: &str = "Test Low";
const BIG: &str = "Name:Test High\nManaCost:3 R\nTypes:Artifact\nOracle:";
const SMALL: &str = "Name:Test Low\nManaCost:X 2 G\nTypes:Artifact\nOracle:";
const KILL: &str = "Name:Test Clear\nTypes:Instant\nManaCost:0\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const SHIELD: &str = "Name:Test Hideaway\nManaCost:3\nTypes:Enchantment\nR:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | Prevent$ True | Description$ Text.\nOracle:Text.";
fn setup(source: &str, cards: &[&str], protect: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[source, BIG, SMALL, KILL, SHIELD], &[]),
        2474,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.life(A, 20);
    sc.cards(A, Hand, &[NAME, "Test Clear"]);
    if protect {
        sc.card(A, Battlefield, "Test Hideaway");
    }
    for card in cards.iter().rev() {
        sc.card(A, Library, card);
    }
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let src = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("4 or greater") && text.contains("for each card put into your hand"),
        "{text}"
    );
    assert_eq!(s.st.stack.len(), 1);
    (s, src)
}
fn hits(s: &Script, src: ObjectId) -> Vec<u32> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::DamageDealt {
                source,
                target: DamageTarget::Player(A),
                amount,
                combat: false,
            } if *source == src => Some(*amount),
            _ => None,
        })
        .collect()
}
#[test]
fn sequential_exiles_mandatory_repeat_and_one_damage_event() {
    let (mut s, src) = setup(SOURCE, &["Forest", HIGH, "Island", HIGH, LOW, HIGH], false);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.zones.exile.len(), 2);
        assert!(g.find(A, Exile, "Island").is_some() && g.find(A, Exile, "Forest").is_some());
        assert_eq!(g.st.zones.list(Library, A).len(), 1);
        assert_eq!(g.st.zones.list(Hand, A).len(), 4);
        assert!(g.find(A, Hand, LOW).is_some());
        assert_eq!(g.st.player(A).drawn_this_turn, 0);
        assert_eq!(g.st.player(A).life, 17);
        assert_eq!(hits(g, src), [3]);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
    let moves = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::ZoneChange {
                from: Library,
                to: Exile,
                ..
            } => Some(Exile),
            Event::ZoneChange {
                from: Exile,
                to: Hand,
                ..
            } => Some(Hand),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(moves, [Exile, Exile, Hand, Exile, Exile, Hand, Exile, Hand]);
}
#[test]
fn exhaustion_keeps_lands_in_exile_and_zero_causes_no_damage() {
    for cards in [&[][..], &["Island", "Forest"], &[HIGH, "Forest"]] {
        let (mut s, id) = setup(SOURCE, cards, false);
        s.pass_all();
        assert!(s.st.zones.list(Library, A).is_empty());
        assert_eq!(s.st.player(A).drawn_this_turn, 0);
        assert_eq!(
            s.st.zones.exile.len(),
            cards.iter().filter(|&&c| c != HIGH).count()
        );
        assert_eq!(
            hits(&s, id),
            if cards.contains(&HIGH) {
                vec![1]
            } else {
                vec![]
            }
        );
    }
}
#[test]
fn damage_uses_prevention_and_departed_source_lifelink() {
    for protected in [true, false] {
        let source = SOURCE.replace("PT:2/2", "PT:2/2\nK:Lifelink");
        let (mut s, id) = setup(&source, &[HIGH, LOW], protected);
        s.cast("Test Clear").target_object(id).pass_all().pass_all();
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert_eq!(hits(&s, id), if protected { vec![] } else { vec![2] });
        assert_eq!(s.st.player(A).life, 20);
        assert_eq!(
            s.count(|e| matches!(e, Event::DamagePrevented { .. })),
            usize::from(protected)
        );
    }
}
#[test]
fn exclude_other_repeat_tests_and_tracking_semantics() {
    for (old, new) in [
        ("Card.cmcGE4", "Card.cmcGT4"),
        ("EQ1", "GE1"),
        ("Card.nonLand", "Card.Creature"),
        ("FoundDestination$ Exile", "FoundDestination$ Hand"),
        ("Origin$ Exile", "Origin$ Graveyard"),
        ("Destination$ Hand", "Destination$ Library"),
        ("Imprinted$Amount", "Remembered$Amount"),
        ("ClearImprinted$ True", "ClearImprinted$ False"),
        ("put into your hand this way", "exiled this way"),
    ] {
        let bad = SOURCE.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
