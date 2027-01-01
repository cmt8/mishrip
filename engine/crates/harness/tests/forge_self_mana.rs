//! D-828. CR 106.3, 400.7, 601.2g–i. An individual source of spent mana.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, mana::ManaType::Green,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script, text::option_line};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STONE: &str = "Name:Test Green Slate\nManaCost:1\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\n\
T:Mode$ SpellCast | ValidCard$ Artifact,Creature | ValidSA$ Spell.ManaFromCard.StrictlySelf | ValidActivatingPlayer$ You | Execute$ More | TriggerDescription$ Text.\n\
SVar:More:DB$ GainLife | LifeAmount$ 2\nOracle:{T}: Add {G}.\\nWhenever you cast an artifact or creature spell using mana produced by this artifact, you gain 2 life.";
const PUP: &str = "Name:Test Leaf Pup\nManaCost:G\nTypes:Creature Dog\nPT:1/1\nOracle:";
const HOUND: &str = "Name:Test Forest Hound\nManaCost:G G\nTypes:Creature Dog\nPT:2/2\nOracle:";
const WISP: &str = "Name:Test Rain Wisp\nManaCost:G\nTypes:Creature Spirit\nPT:1/1\nA:AB$ Mana | Cost$ ExileFromHand<1/CARDNAME> | Produced$ G | ActivationZone$ Hand | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Shift Stone\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Artifact | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile target artifact, then return that card to the battlefield under its owner's control.";
const DOUBLE: &str = "Name:Test Deep Well\nManaCost:2\nTypes:Enchantment\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Again | Description$ Text.\n\
SVar:Again:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![PUP, HOUND, WISP, BOUNCE, DOUBLE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        828,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn tap(s: &mut Script, id: ObjectId) {
    s.pick(
        "tap exact source",
        |_, o| matches!(o,OptionDesc::TapForMana{source,mana:Green,..}if *source==id),
    );
}
#[test]
fn identical_sources_produce_distinguishable_units_in_either_order() {
    for order in [false, true] {
        for spend in [0, 1] {
            let mut sc = scene(&[STONE]);
            let mut ids = sc.cards(A, Battlefield, &["Test Green Slate"; 2]);
            if order {
                ids.reverse();
            }
            sc.cards(A, Hand, &["Test Leaf Pup"; 2]);
            let mut s = Script::new(sc.build());
            for id in &ids {
                tap(&mut s, *id);
            }
            s.cast("Test Leaf Pup");
            assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Green });
            let view = player_view(&s.st, A);
            assert_ne!(
                option_line(&view, &s.options()[0]),
                option_line(&view, &s.options()[1])
            );
            for (option, id) in s.options().iter().zip(&ids) {
                assert!(option_line(&view, option).contains(&format!("#{}", id.0)));
            }
            let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
            let idx = s.events.len();
            for g in [&mut s, &mut replay] {
                let answer=g.options().iter().map(|o|u32::from(matches!(o,OptionDesc::PoolMana{origin,..} if origin.source==Some(ids[spend])))).collect();
                g.respond(Response::Allocate(answer));
                assert_eq!(g.st.stack.len(), 2);
                assert_eq!(player_view(&g.st, B).stack[1].ability_of, Some(ids[spend]));
                g.pass_all().pass_all().cast("Test Leaf Pup");
                assert_eq!(
                    player_view(&g.st, B).stack[1].ability_of,
                    Some(ids[1 - spend])
                );
                g.pass_all().pass_all();
                assert_eq!(g.st.player(A).life, 24);
            }
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
            assert_eq!(&s.events[idx..], &replay.events);
        }
    }
}
// CR 110.4b. Permanent spells only, even with a color restriction.
#[test]
fn the_right_mana_does_not_make_an_instant_a_permanent_spell() {
    const WIND: &str = "Name:Test Leaf Wind\nManaCost:G\nTypes:Instant\n\
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.";
    for filter in ["Permanent", "Permanent.Green"] {
        let source = STONE.replace("Artifact,Creature", filter);
        for (card, expected) in [("Test Leaf Pup", 2), ("Test Leaf Wind", 1)] {
            let mut sc = scene(&[&source, WIND]);
            let id = sc.card(A, Battlefield, "Test Green Slate");
            sc.card(A, Hand, card);
            let mut s = Script::new(sc.build());
            tap(&mut s, id);
            s.cast(card).pay();
            assert_eq!(s.st.stack.len(), expected);
        }
    }
}
#[test]
fn grouped_and_restricted_units_produce_one_trigger_per_cast() {
    for restricted in [false, true] {
        let src = if restricted {
            STONE.replace("Produced$ G", "Produced$ G | RestrictValid$ Spell.Creature")
        } else {
            STONE.into()
        };
        let mut sc = scene(&[&src]);
        let id = sc.card(A, Battlefield, "Test Green Slate");
        sc.card(A, Battlefield, "Test Deep Well");
        sc.card(A, Hand, "Test Forest Hound");
        let mut s = Script::new(sc.build());
        tap(&mut s, id);
        s.cast("Test Forest Hound").pay().pass_all().pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..} if *source==id)),
            1
        );
        assert_eq!(s.st.player(A).life, 22);
    }
}
#[test]
fn a_returned_permanent_has_no_claim_on_the_old_mana() {
    let mut sc = scene(&[STONE]);
    let id = sc.card(A, Battlefield, "Test Green Slate");
    sc.cards(A, Hand, &["Test Shift Stone", "Test Leaf Pup"]);
    let mut s = Script::new(sc.build());
    tap(&mut s, id);
    s.cast("Test Shift Stone")
        .target_object(id)
        .pay()
        .pass_all();
    let back = s.find(A, Battlefield, "Test Green Slate").unwrap();
    assert_ne!(back, id);
    s.cast("Test Leaf Pup").pay();
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn hidden_sources_have_no_battlefield_id_and_no_catalog_observer_means_plain_mana() {
    let mut sc = scene(&[STONE]);
    sc.card(A, Battlefield, "Test Green Slate");
    let old = sc.card(A, Hand, "Test Rain Wisp");
    sc.card(A, Hand, "Test Leaf Pup");
    let mut s = Script::new(sc.build());
    s.pick(
        "from hand",
        |_, o| matches!(o,OptionDesc::ExileForMana{source,..} if *source==old),
    );
    assert!(player_view(&s.st, B).players[0].origin_mana.is_empty());
    s.cast("Test Leaf Pup");
    assert_eq!(s.st.stack.len(), 1);
    let mut sc = scene(&[]);
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.card(A, Hand, "Test Leaf Pup");
    let mut s = Script::new(sc.build());
    s.tap("Forest", Green)
        .tap("Forest", Green)
        .cast("Test Leaf Pup");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.player(A).origin_mana.is_empty());
}
#[test]
fn the_public_mana_information_cannot_distinguish_hidden_cards() {
    let view = |hidden: &str| {
        let mut sc = scene(&[STONE]);
        sc.card(A, Library, hidden);
        sc.card(A, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        s.tap("Forest", Green);
        player_view(&s.st, B)
    };
    assert_eq!(view("Test Green Slate"), view("Forest"));
}
#[test]
fn reject_another_origin_and_a_copy_event() {
    for bad in [
        STONE.replace("StrictlySelf", "Other"),
        STONE.replace("SpellCast", "SpellCastOrCopy"),
        STONE.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
