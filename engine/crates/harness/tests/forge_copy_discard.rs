//! D-1351. Copying the public card of one discard, not targeting it.
use card_model::{AbilityDef, CardType, Color, Keyword, Trigger, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Rain Guide\nManaCost:2\nTypes:Artifact\n\
    T:Mode$ Discarded | ValidCard$ Creature.YouOwn | TriggerZones$ Battlefield | Execute$ Cast | TriggerDescription$ Text.\n\
    SVar:Cast:AB$ CopyPermanent | Cost$ U | Defined$ TriggeredCard | SetPower$ 3 | SetToughness$ 2 | SetColor$ Red | SetCreatureTypes$ Bird | TokenTapped$ True\nOracle:Text.";
const FOOD: &str = "Name:Test Rain Cake\nManaCost:G W\nTypes:Artifact Creature Food Shapeshifter\nPT:1/4\nK:Trample\nK:Changeling\nOracle:Text.";
const MAD: &str =
    "Name:Test Rain Fox\nManaCost:4 R\nTypes:Creature Fox\nPT:4/1\nK:Madness:0\nOracle:Text.";
const TOSS: &str = "Name:Test Rain Gust\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Mode$ Random | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Target player discards a card at random.";
const BOX: &str = "Name:Test Rain Box\nManaCost:2\nTypes:Artifact\n\
    R:Event$ Moved | ValidCard$ Card.YouCtrl | EffectOnly$ True | ActiveZones$ Battlefield | Discard$ True | ReplaceWith$ Store | Optional$ True | Description$ Text.\n\
    SVar:Store:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | NoShuffle$ True | Hidden$ True\nOracle:Text.";
const RETURN: &str = "Name:Test Rain Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const AGAIN: &str = "Name:Test Rain Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(mana: bool) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[GUIDE, FOOD, MAD, TOSS, BOX, RETURN, AGAIN], &[]),
        1351,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Battlefield, "Test Rain Guide");
    if mana {
        sc.card(A, Battlefield, "Island");
    }
    sc.card(A, Hand, "Test Rain Gust");
    sc
}
fn pay(s: &mut Script, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("payment", |_, o| {
        if yes {
            matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    })
    .pay();
}
fn copies(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| s.st.object(*id).is_token)
        .collect()
}
#[test]
fn public_discard_or_last_known_copy_keeps_food_loses_changeling_and_copies_its_exceptions() {
    for take_back in [false, true] {
        let mut sc = scene(true);
        sc.card(A, Hand, "Test Rain Cake");
        sc.cards(B, Hand, &["Test Rain Lift", "Test Rain Echo"]);
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Battlefield, "Test Rain Guide").unwrap())).join(" ");
        assert!(
            text.contains("copy of that card") && text.contains("3/2") && text.contains("Bird"),
            "{text}"
        );
        s.cast("Test Rain Gust").target_player(A).pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        if take_back {
            s.pass()
                .cast("Test Rain Lift")
                .target("Test Rain Cake")
                .pay()
                .pass_all();
        }
        s.pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            pay(g, true);
            let first = copies(g)[0];
            assert!(g.st.object(first).tapped);
            g.pass()
                .cast("Test Rain Echo")
                .target_object(first)
                .pay()
                .pass_all();
            let ids = copies(g);
            assert_eq!(ids.len(), 2);
            assert!(!g.st.object(ids[1]).tapped);
            for id in ids {
                let c = chars(&g.st, id);
                assert_eq!((c.power, c.toughness), (Some(3), Some(2)));
                assert_eq!(c.colors, [Color::Red]);
                assert_eq!(c.mana_value(), 2);
                assert!(c.is(CardType::Artifact) && c.is(CardType::Creature));
                assert!(
                    c.has_subtype("Food")
                        && c.has_subtype("Bird")
                        && !c.has_subtype("Fox")
                        && !c.has_subtype("Shapeshifter")
                );
                assert!(c.keywords.contains(&Keyword::Trample));
                assert!(!c.keywords.contains(&Keyword::Changeling));
            }
            assert!(
                g.find(
                    A,
                    if take_back { Hand } else { Graveyard },
                    "Test Rain Cake"
                )
                .is_some()
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn an_unrevealed_discard_on_top_does_not_trigger_a_creature_check() {
    let mut sc = scene(true);
    sc.card(A, Battlefield, "Test Rain Box");
    let old = sc.card(A, Hand, "Test Rain Cake");
    let mut s = Script::new(sc.build());
    s.cast("Test Rain Gust").target_player(A).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
    s.pick("top", |_, o| *o == OptionDesc::Card { card: old });
    assert!(s.find(A, Library, "Test Rain Cake").is_some());
    assert!(s.st.stack.is_empty() && copies(&s).is_empty());
}
#[test]
fn a_public_madness_discard_before_and_after_the_madness_trigger() {
    for (first, cast) in [(true, true), (true, false), (false, false)] {
        let mut sc = scene(true);
        sc.card(A, Hand, "Test Rain Fox");
        let mut s = Script::new(sc.build());
        s.cast("Test Rain Gust").target_player(A).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        let index=s.options().iter().position(|o|matches!(o,OptionDesc::Trigger{ability,..} if matches!(s.st.catalog.ability(*ability),AbilityDef::Triggered{when:Trigger::Madness,..}))).unwrap();
        let top = if first { index } else { 1 - index };
        s.respond(Response::Order(vec![1 - top, top])).pass_all();
        if first {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
            if cast {
                s.respond(Response::Pick(vec![0])).pay().pass_all();
            } else {
                s.respond(Response::Pick(vec![]));
            }
            s.pass_all();
        }
        pay(&mut s, true);
        let tokens = copies(&s);
        assert_eq!(tokens.len(), 1);
        assert_eq!(chars(&s.st, tokens[0]).power, Some(3));
        if !first {
            assert!(s.find(A, Exile, "Test Rain Fox").is_some());
        }
    }
}
#[test]
fn no_copy_for_declined_or_unaffordable_payment_or_a_different_discard() {
    for (mana, who, card) in [
        (true, A, "Test Rain Cake"),
        (false, A, "Test Rain Cake"),
        (true, B, "Test Rain Cake"),
        (true, A, "Forest"),
    ] {
        let mut sc = scene(mana);
        sc.card(who, Hand, card);
        let mut s = Script::new(sc.build());
        s.cast("Test Rain Gust").target_player(who).pay().pass_all();
        if who == A && card != "Forest" {
            s.pass_all();
            if s.kind() == ChoiceKind::PayUnlessCost {
                pay(&mut s, false);
            }
        }
        assert!(s.st.stack.is_empty() && copies(&s).is_empty());
    }
}
#[test]
fn reject_unbound_or_grouped_models() {
    for bad in [
        GUIDE.replace("Creature.YouOwn", "Card.YouCtrl"),
        GUIDE.replace("Mode$ Discarded", "Mode$ DiscardedAll"),
        GUIDE.replace("Defined$ TriggeredCard", "Defined$ TriggeredCardLKICopy"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn both_faces_of_a_discarded_double_faced_model_copy_with_the_exceptions() {
    let dusk = "Name:Test Rain Moon\nManaCost:2\nTypes:Creature Cat\nPT:2/1\n\
        A:AB$ SetState | Cost$ 0 | Mode$ Transform | Defined$ Self | SpellDescription$ Text.\n\
        AlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
        Name:Test Rain Sun\nManaCost:no cost\nColors:white\nTypes:Creature Bear\nPT:4/5\nK:Vigilance\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[GUIDE, TOSS, dusk], &[]),
        1351,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Test Rain Guide", "Island"]);
    sc.cards(A, Hand, &["Test Rain Gust", "Test Rain Moon"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Rain Gust")
        .target_player(A)
        .pay()
        .pass_all()
        .pass_all();
    pay(&mut s, true);
    let token = copies(&s)[0];
    assert_eq!(chars(&s.st, token).name, "Test Rain Moon");
    s.pick(
        "transform",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==token),
    )
    .pay()
    .pass_all();
    let c = chars(&s.st, token);
    assert_eq!(c.name, "Test Rain Sun");
    assert!(c.keywords.contains(&Keyword::Vigilance));
    assert_eq!((c.power, c.toughness), (Some(3), Some(2)));
    assert_eq!(c.colors, [Color::Red]);
    assert!(c.has_subtype("Bird") && !c.has_subtype("Bear"));
}
