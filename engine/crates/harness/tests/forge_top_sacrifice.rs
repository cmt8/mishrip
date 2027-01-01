//! D-2368. See docs/rules-notes/d2368-top-sacrifice.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, client::Seat, layers::chars,
    player_view, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WINDOW: &str = "Test Amber Window";
const GRANT:&str="Name:Test Amber Window
ManaCost:1
Types:Enchantment
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouOwn | AffectedZone$ Library | MayLookAt$ You | Description$ Text.
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouOwn+nonLand | AffectedZone$ Library | MayPlay$ True | RaiseCost$ Sac<1/Permanent.nonLand/nonland permanent> | Description$ Text.
Oracle:Text.";
const OPEN:&str="Name:Test Amber Gate
ManaCost:1
Types:Artifact
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayPlay$ True | Description$ Text.
Oracle:Text.";
const CHIME: &str = "Name:Test Amber Chime\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const SEED: &str = "Name:Test Amber Seed\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Amber Fox\nManaCost:0\nTypes:Creature Fox\nPT:4/1\nOracle:";
const VEIL: &str =
    "Name:Test Amber Seal\nManaCost:7\nTypes:Creature Seal\nPT:5/6\nK:Disguise:1\nOracle:Text.";
const DRAIN: &str = "Name:Test Amber Bond
ManaCost:0
Types:Sorcery
A:SP$ GainLife | Cost$ 0 Sac<1/Creature> | LifeAmount$ Strength | SpellDescription$ Text.
SVar:Strength:Sacrificed$CardPower
Oracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GRANT, OPEN, CHIME, SEED, FOX, VEIL, DRAIN], &[]),
        2368,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc.card(A, Battlefield, WINDOW);
    sc
}
fn top(s: &Script) -> Option<ObjectId> {
    assert!(player_view(&s.st, B).players[0].library_top.is_none());
    assert!(
        seat_view(&s.st, Seat::Spectator).players[0]
            .library_top
            .is_none()
    );
    player_view(&s.st, A).players[0]
        .library_top
        .as_ref()
        .map(|o| o.id)
}
fn offered(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ZoneCast { .. }))
}
fn cast(s: &mut Script) -> &mut Script {
    s.pick("top", |_, o| matches!(o, OptionDesc::ZoneCast { .. }))
}
fn sacrifice(s: &mut Script, name: &str) {
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.pick(
        "nonland",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}

#[test]
fn repeated_casts_keep_the_next_card_private_until_after_payment() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Amber Chime");
    sc.card(A, Battlefield, "Test Amber Chime");
    let fox = sc.card(A, Library, "Test Amber Fox");
    let seed = sc.card(A, Library, "Test Amber Seed");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, WINDOW).unwrap())).join(" ");
    assert!(text.contains("sacrificing a nonland permanent"), "{text}");
    assert_eq!(top(&s), Some(seed));
    assert!(!s.can_cast("Test Amber Seed"));
    cast(&mut s);
    assert_eq!(top(&s), None);
    s.pay();
    assert_eq!(top(&s), None);
    assert_eq!(s.options().len(), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        sacrifice(g, "Test Amber Chime");
        assert_eq!(top(g), Some(fox));
        assert!(!offered(g)); // Creature with a nonempty stack.
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
        cast(g);
        sacrifice(g, WINDOW);
        assert_eq!(top(g), None);
        g.pass_all();
        assert!(g.find(A, Battlefield, "Test Amber Fox").is_some());
        assert!(g.find(A, Graveyard, WINDOW).is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn disjoint_sacrifices_keep_the_spell_payment_for_power() {
    for with_fox in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Forest");
        if with_fox {
            sc.card(A, Battlefield, "Test Amber Fox");
        }
        sc.card(A, Library, "Test Amber Bond");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s), with_fox);
        if with_fox {
            cast(&mut s);
            assert_eq!(s.options().len(), 1);
            sacrifice(&mut s, WINDOW);
            sacrifice(&mut s, "Test Amber Fox");
            s.pass_all().keep_graveyard_order().pass_all();
            assert_eq!(s.st.player(A).life, 44);
        }
    }
}

#[test]
fn a_face_down_cast_keeps_the_nonland_price_and_costs_three() {
    for mana in [2, 3] {
        let mut sc = scene();
        for _ in 0..mana {
            sc.card(A, Battlefield, "Forest");
        }
        sc.card(A, Library, "Test Amber Seal");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s), mana == 3);
        if mana == 3 {
            assert!(s.has(|_, o| matches!(
                o,
                OptionDesc::ZoneCast {
                    face_down: Some(_),
                    ..
                }
            )));
            cast(&mut s).pay();
            assert_eq!(s.options().len(), 1);
            sacrifice(&mut s, WINDOW);
            let id = s.st.stack[0].id;
            assert!(s.st.object(id).face_down.is_some());
            assert_eq!(chars(&s.st, id).power, Some(2));
            s.pass_all();
        }
    }
}

#[test]
fn lands_are_unavailable_and_a_separate_permission_does_not_inherit_this_cost() {
    let mut sc = scene();
    let land = sc.card(A, Library, "Forest");
    let s = Script::new(sc.build());
    assert_eq!(top(&s), Some(land));
    assert!(!offered(&s));
    assert!(!s.has(|_, o| *o == OptionDesc::PlayLand { card: land }));
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Amber Gate");
    sc.card(A, Library, "Test Amber Fox");
    let mut s = Script::new(sc.build());
    assert!(offered(&s));
    s.cast("Test Amber Fox").pay().pass_all();
    assert!(s.find(A, Battlefield, WINDOW).is_some());
    assert!(s.find(A, Battlefield, "Test Amber Gate").is_some());
    assert!(s.find(A, Battlefield, "Test Amber Fox").is_some());
}

#[test]
fn unsupported_prices_and_missing_visibility_do_not_grant_unpriced_casts() {
    for bad in [
        GRANT.replace("Sac<1/", "Sac<2/"),
        GRANT.replace("Permanent.nonLand", "Land"),
        GRANT.replace("YouOwn+nonLand", "YouOwn"),
        GRANT.replace("MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 1"),
        GRANT
            .lines()
            .filter(|l| !l.contains("MayLookAt"))
            .collect::<Vec<_>>()
            .join("\n"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
