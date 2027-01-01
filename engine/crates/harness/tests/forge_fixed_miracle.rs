//! D-2155. See docs/rules-notes/d2155-fixed-miracle.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Silk Gate";
const FREE: &str = "Name:Test Silk Gate\nManaCost:3\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Card.nonLand+YouOwn | AffectedZone$ Hand | AddKeyword$ Miracle:0 | Description$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Ink Gate\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Card.Instant+YouOwn,Card.Sorcery+YouOwn | AffectedZone$ Hand | AddKeyword$ Miracle:2 | Description$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Read Ink\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Silk Fox\nManaCost:X 1 W\nTypes:Creature Fox\nPT:1/1\nK:etbCounter:P1P1:X\nSVar:X:Count$xPaid\nOracle:Text.";
const SONG: &str = "Name:Test Silk Song\nManaCost:no cost\nColors:white\nTypes:Sorcery\nK:Suspend:2:W\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Close Gate\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const TAX: &str = "Name:Test Gate Toll\nManaCost:2\nTypes:Artifact\nS:Mode$ RaiseCost | Activator$ Opponent | Type$ Spell | Amount$ 1 | Description$ Text.\nOracle:Text.";
fn scene(grant: &str, player: PlayerId, draw: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FREE, TWO, DRAW, FOX, SONG, DENY, TAX], &[]),
        2155,
    );
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(player, Battlefield, grant);
    let text = rules_text(sc.st.card_def(id)).join(" ");
    let clause = if grant == NAME {
        "nonland card in your hand has miracle {0}"
    } else {
        "instant and sorcery card in your hand has miracle {2}"
    };
    assert!(text.contains(clause), "{text}");
    sc.card(A, Hand, "Test Read Ink");
    sc.card(B, Hand, "Test Close Gate");
    sc.cards(A, Library, &["Test Silk Song", draw]);
    sc
}
fn draw(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Read Ink").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::RevealFirstDraw);
    assert_eq!(s.who(), A);
    assert!(player_view(&s.st, B).decision.is_none());
    s
}
fn reveal(s: &mut Script) {
    s.pick("reveal", |_, o| matches!(o, OptionDesc::Card { .. }));
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn cr_107_3b_zero_price_forces_x_zero_and_survives_grantor_removal() {
    let mut s = draw(scene(NAME, A, "Test Silk Fox"));
    reveal(&mut s);
    s.cast("Test Close Gate").target(NAME).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    let id = s.find(A, Hand, "Test Silk Fox").unwrap();
    assert!(player_view(&s.st, B).revealed.iter().any(|o| o.id == id));
    let mut t = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut t] {
        g.pass_all().cast_with("Test Silk Fox").pay();
        assert_eq!(g.st.stack[0].x, 0);
        assert_eq!(chars(&g.st, g.st.stack[0].id).mana_value(), 2);
        g.pass_all();
        let fox = g.find(A, Battlefield, "Test Silk Fox").unwrap();
        assert_eq!(g.st.object(fox).counters_of(CounterKind::PlusOne), 0);
        assert!(player_view(&g.st, B).revealed.is_empty());
    }
    assert_eq!(s.st.state_hash(), t.st.state_hash());
}
#[test]
fn cr_118_6_fixed_price_can_cast_a_card_without_a_mana_cost() {
    for mana in [1, 2] {
        let mut sc = scene("Test Ink Gate", A, "Test Silk Song");
        for _ in 0..mana {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = draw(sc);
        reveal(&mut s);
        s.pass_all();
        if mana == 2 {
            s.cast_with("Test Silk Song").pay().pass_all();
            assert_eq!(s.st.player(A).life, 44);
        } else {
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.player(A).life, 40);
        }
    }
}
#[test]
fn cr_601_2f_taxes_still_apply_and_declining_ends_the_permission() {
    for n in [1, 2] {
        let mut sc = scene(NAME, A, "Test Silk Song");
        sc.card(B, Battlefield, "Test Gate Toll");
        for _ in 0..n {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = draw(sc);
        reveal(&mut s);
        s.pass_all();
        if n == 2 {
            assert!(s.can_cast_with("Test Silk Song"));
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(!s.can_cast_with("Test Silk Song"));
        assert!(s.st.stack.is_empty());
        assert!(player_view(&s.st, B).revealed.is_empty());
    }
}
#[test]
fn wrong_owner_lands_and_other_types_do_not_reveal_even_with_a_qualifying_second_draw() {
    for (grant, player, card) in [
        (NAME, A, "Forest"),
        (NAME, B, "Test Silk Fox"),
        ("Test Ink Gate", A, "Test Silk Fox"),
    ] {
        let mut s = draw(scene(grant, player, card));
        assert_eq!(s.options(), [OptionDesc::Decline]);
        s.respond(Response::Pick(vec![0]));
        assert_eq!(s.st.player(A).drawn_this_turn, 2);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn cr_607_2h_the_revealed_instance_controls_the_price() {
    for price in ["{0}", "{2}"] {
        let mut sc = scene(NAME, A, "Test Silk Song");
        sc.card(A, Battlefield, "Test Ink Gate");
        let mut s = draw(sc);
        assert_eq!(s.options().len(), 2);
        s.pick("one price",|_,o|matches!(o,OptionDesc::RevealMiracle{price:Some(mana),..} if mana.to_text()==price)).pass_all();
        if price == "{0}" {
            s.cast_with("Test Silk Song").pay().pass_all();
            assert_eq!(s.st.player(A).life, 44);
        } else {
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.player(A).life, 40);
        }
    }
}
#[test]
fn reject_unbound_or_inapplicable_grants() {
    for bad in [
        FREE.replace("YouOwn", "OppOwn"),
        FREE.replace("Hand |", "Library |"),
        FREE.replace("Miracle:0", "Miracle:X"),
        TWO.replace("Sorcery+YouOwn", "Sorcery+OppOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
