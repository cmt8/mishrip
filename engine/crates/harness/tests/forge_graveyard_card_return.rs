//! D-2117. See docs/rules-notes/d2117-graveyard-card-return.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, players, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAKER: &str = "Test Glass Archivist";
const WATCH: &str = "Name:Test Glass Archivist\nManaCost:3\nTypes:Legendary Planeswalker Nissa\nLoyalty:2\n\
 A:AB$ Effect | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Ultimate$ True | Name$ Emblem — Test Glass Archivist | StaticAbilities$ Keep | Triggers$ Reclaim | Stackable$ False | Duration$ Permanent | SpellDescription$ You get an emblem.\n\
 SVar:Keep:Mode$ Continuous | Affected$ You | SetMaxHandSize$ Unlimited | Description$ Text.\n\
 SVar:Reclaim:Mode$ ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Card.!token+YouOwn | OptionalDecider$ You | TriggerZones$ Command | Execute$ Take | TriggerDescription$ Text.\n\
 SVar:Take:DB$ ChangeZone | Defined$ TriggeredCardLKICopy | Origin$ Graveyard | Destination$ Hand\nOracle:You get an emblem with two abilities.";
const MILL: &str = "Name:Test Summer Rain\nManaCost:0\nTypes:Instant\nA:SP$ Mill | ValidTgts$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Glass Cutter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const AWAY: &str = "Name:Test Solitude\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test Charmstone\nManaCost:1\nTypes:Artifact\nOracle:";
const BAN: &str = "Name:Test Cinder Storm\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
 SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const COPY: &str = "Name:Test Other Rain\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, MILL, KILL, AWAY, STONE, BAN, COPY], &[]),
        2117,
    );
    sc.turn(A, Step::PrecombatMain);
    let maker = sc.card(A, Battlefield, MAKER);
    sc.counters(maker, CounterKind::LOYALTY, 2);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        B,
        Hand,
        &["Test Summer Rain", "Test Glass Cutter", "Test Solitude"],
    );
    sc
}
fn emblem(s: &mut Script) {
    s.activate(MAKER).pay();
    assert!(s.find(A, Graveyard, MAKER).is_some());
    assert_eq!(players::max_hand_size(&s.st, A), Some(7));
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(players::max_hand_size(&s.st, A), None);
    assert_eq!(players::max_hand_size(&s.st, B), Some(7));
    assert_eq!(s.st.zones.command.len(), 1);
}
fn decide(s: &mut Script, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.who(), A);
    s.pick("return", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn maker_is_already_gone_and_two_milled_cards_give_independent_choices() {
    let mut s = Script::new(scene().build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, MAKER).unwrap())).join(" ");
    assert!(
        text.contains("no maximum hand size") && text.contains("may return"),
        "{text}"
    );
    emblem(&mut s);
    s.pass()
        .cast("Test Summer Rain")
        .target_player(A)
        .pay()
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0])).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut saved, &mut s] {
        decide(g, true);
        g.pass_all();
        decide(g, false);
        assert_eq!(g.st.zones.hands[A.index()].len(), 1);
        assert_eq!(g.st.zones.graveyards[A.index()].len(), 2);
        assert!(g.find(A, Graveyard, MAKER).is_some());
        assert!(g.find(B, Graveyard, "Test Summer Rain").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn uses_the_cards_owner_and_does_not_offer_a_card_removed_in_response() {
    for leave in [false, true] {
        let mut sc = scene();
        let stone = sc.card(A, Battlefield, "Test Charmstone");
        let old = sc.card(A, Graveyard, "Test Charmstone");
        let mut st = sc.build();
        let o = st.objects.get_mut(&stone).unwrap();
        o.controller = B;
        o.last_controller = B;
        st.generation += 1;
        let mut s = Script::new(st);
        emblem(&mut s);
        s.pass()
            .cast("Test Glass Cutter")
            .target_object(stone)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), 1);
        if leave {
            let new = *s.st.zones.graveyards[A.index()]
                .iter()
                .find(|&&id| id != old && s.name(id) == "Test Charmstone")
                .unwrap();
            s.pass()
                .cast("Test Solitude")
                .target_object(new)
                .pay()
                .pass_all();
        }
        s.pass_all();
        if !leave {
            decide(&mut s, true);
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.find(A, Graveyard, "Test Charmstone"), Some(old));
        assert_eq!(s.find(A, Hand, "Test Charmstone").is_some(), !leave);
    }
}
#[test]
fn spell_cards_qualify_but_spell_copies_do_not() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Summer Rain", "Test Other Rain"]);
    let mut s = Script::new(sc.build());
    emblem(&mut s);
    s.cast("Test Summer Rain")
        .target_player(B)
        .pay()
        .cast("Test Other Rain")
        .target("Test Summer Rain")
        .pay()
        .pass_all();
    s.pass_all();
    decide(&mut s, true);
    assert!(s.find(A, Hand, "Test Other Rain").is_some());
    s.pass_all().keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().keep_graveyard_order().pass_all();
    decide(&mut s, true);
    assert!(s.find(A, Hand, "Test Summer Rain").is_some());
    assert!(s.st.stack.is_empty());
}
#[test]
fn no_trigger_for_replaced_moves() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Cinder Storm");
    let mut s = Script::new(sc.build());
    emblem(&mut s);
    s.pass().cast("Test Cinder Storm").pay().pass_all();
    s.pass()
        .cast("Test Summer Rain")
        .target_player(A)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.exile.len(), 2);
}
#[test]
fn refuse_grouped_and_unrelated_arrivals() {
    for bad in [
        WATCH.replace("Origin$ Any", "Origin$ Exile"),
        WATCH.replace("Destination$ Graveyard", "Destination$ Exile"),
        WATCH
            .replace("Mode$ ChangesZone", "Mode$ ChangesZoneAll")
            .replace("ValidCard$", "ValidCards$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
