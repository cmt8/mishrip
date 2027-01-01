//! D-1107. CR 303.4m, 400.7f, 603.10a, 608.2h and 707.2.
use card_model::CounterKind;
use engine_core::{
    GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const AURA: &str = "Name:Test Woven Flight\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Creature.YouCtrl:creature you control\n\
A:AB$ Attach | Cost$ 0 | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ Make | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Make:DB$ CopyPermanent | Defined$ Enchanted | SetPower$ 1 | SetToughness$ 3\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.EnchantedBy+Bird | TriggerZones$ Battlefield | Execute$ Back | TriggerDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Defined$ Self\nOracle:Text.";
const BIRD: &str =
    "Name:Test Sea Bird\nManaCost:2\nTypes:Creature Bird\nPT:3/4\nK:Flying\nOracle:Flying";
const WOLF: &str = "Name:Test Sea Wolf\nManaCost:2\nTypes:Creature Wolf\nPT:2/4\nOracle:";
const FALL: &str = "Name:Test Sea Wind\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test High Tide\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Permanent.nonLand | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Woven Flight";
fn scene(bird: bool) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[AURA, BIRD, WOLF, FALL, SWEEP], &[]),
        1107,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Sea Wind", "Test Sea Wind", "Test High Tide"],
    );
    let first = sc.card(A, Battlefield, "Test Sea Bird");
    sc.counters(first, CounterKind::PlusOne, 2);
    let second = sc.card(A, Battlefield, "Test Sea Wolf");
    let aura = sc.card(A, Battlefield, NAME);
    sc.attach(aura, if bird { first } else { second });
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    (s, aura, first, second)
}
fn wind(s: &mut Script, id: ObjectId) {
    s.cast("Test Sea Wind").target_object(id).pay().pass_all();
}
fn token(s: &Script, expected: Option<&str>) {
    let tokens: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .copied()
            .collect();
    assert_eq!(tokens.len(), usize::from(expected.is_some()));
    if let Some(name) = expected {
        let c = chars(&s.st, tokens[0]);
        assert_eq!(c.name, name);
        assert_eq!((c.power, c.toughness), (Some(1), Some(3)));
        assert_eq!(c.has(card_model::Keyword::Flying), name == "Test Sea Bird");
    }
}

#[test]
fn the_current_host_controls_both_the_copy_and_the_later_death_test() {
    for moved in [false, true] {
        let (mut s, _, bird, wolf) = scene(true);
        if moved {
            s.activate(NAME).target_object(wolf).pay().pass_all();
        }
        s.pass_all();
        token(
            &s,
            Some(if moved {
                "Test Sea Wolf"
            } else {
                "Test Sea Bird"
            }),
        );
        wind(&mut s, bird);
        if moved {
            assert!(s.st.stack.is_empty());
            assert!(s.find(A, Battlefield, NAME).is_some());
            wind(&mut s, wolf);
            assert!(s.st.stack.is_empty());
            assert!(s.find(A, Graveyard, NAME).is_some());
        } else {
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert!(s.find(A, Hand, NAME).is_some());
        }
    }
}

#[test]
fn a_host_leaving_first_is_not_copied_but_the_aura_can_return() {
    for bird in [true, false] {
        let (mut s, _, first, second) = scene(bird);
        wind(&mut s, if bird { first } else { second });
        assert_eq!(s.st.stack.len(), 1 + usize::from(bird));
        if bird {
            s.pass_all();
        }
        assert_eq!(s.find(A, Hand, NAME).is_some(), bird);
        s.pass_all();
        token(&s, None);
    }
}

#[test]
fn an_aura_leaving_first_keeps_the_model_even_if_the_creature_also_leaves() {
    for destroy_host in [true, false] {
        let (mut s, aura, bird, _) = scene(true);
        wind(&mut s, aura);
        if destroy_host {
            wind(&mut s, bird);
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            token(g, Some("Test Sea Bird"));
            assert!(g.find(A, Graveyard, NAME).is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn moving_then_departing_preserves_the_new_models_last_values() {
    let (mut s, _, _, wolf) = scene(true);
    s.activate(NAME).target_object(wolf).pay().pass_all();
    s.cast("Test High Tide")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    token(&s, Some("Test Sea Wolf"));
    assert!(s.find(A, Graveyard, NAME).is_some());
}

#[test]
fn simultaneous_departures_preserve_both_the_model_and_the_return() {
    let (mut s, _, _, _) = scene(true);
    s.cast("Test High Tide")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.find(A, Hand, NAME).is_some());
    s.pass_all();
    token(&s, Some("Test Sea Bird"));
}

#[test]
fn a_host_filter_cannot_silently_drop_another_qualification() {
    for bad in [
        AURA.replace("+Bird", "+Bird+Unparsed"),
        AURA.replace("+Bird", "+Unparsed"),
        AURA.replace("EnchantedBy+Bird", "Bird"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
