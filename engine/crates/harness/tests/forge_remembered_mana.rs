//! D-526. See docs/rules-notes/d526-remembered-mana.md.
use engine_core::mana::ManaType::Green;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library};
use engine_core::{Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HUNT: &str = "Name:Test Trail\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Dig | ValidTgts$ Opponent | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Permit | SpellDescription$ Text.\n\
SVar:Permit:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Look | Duration$ UntilTheEndOfYourNextTurn | ForgetOnMoved$ Exile | SubAbility$ End\n\
SVar:Look:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreType$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const NOTE: &str = "Name:Test Sketch\nManaCost:C U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TAP: &str = "Name:Test Vault\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
const BLEAK: &str = "Name:Test Bleak Hill\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
fn scene(hunt: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[hunt, NOTE, TAP, BLEAK], &[]),
        526,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Trail");
    sc.card(A, Hand, "Test Sketch");
    sc.card(B, Library, "Test Sketch");
    sc
}
fn offered(s: &Script, card: ObjectId) -> bool {
    s.has(|_, o| *o == OptionDesc::CastSpell { card })
}
fn resolve(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Trail").target_player(B).pay().pass_all();
    s
}

#[test]
fn cr_609_4b_only_the_named_object_can_spend_any_mana_type() {
    let mut sc = scene(HUNT);
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let mut s = resolve(sc);
    let named = s.find(B, Exile, "Test Sketch").unwrap();
    let normal = s.find(A, Hand, "Test Sketch").unwrap();
    assert!(
        player_view(&s.st, B)
            .lasting
            .iter()
            .any(|l| l.objects.contains(&named))
    );
    assert!(offered(&s, named));
    assert!(!offered(&s, normal));
    s.pick("cast the card from exile", |_, o| {
        *o == OptionDesc::CastSpell { card: named }
    });
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pay();
        assert!(
            g.events
                .iter()
                .any(|e| matches!(e,Event::ManaPaid{player:A,mana,..} if mana==&[Green,Green]))
        );
        g.pass_all();
        assert_eq!(g.st.player(A).life, 22);
        assert!(g.find(B, Graveyard, "Test Sketch").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn cr_106_6_producer_restrictions_still_apply() {
    for restricted in [false, true] {
        let text = if restricted {
            HUNT.into()
        } else {
            HUNT.replace("MayPlayIgnoreType$ True | ", "")
        };
        let mut sc = scene(&text);
        sc.card(A, Battlefield, "Forest");
        sc.card(
            A,
            Battlefield,
            if restricted { "Test Vault" } else { "Forest" },
        );
        let s = resolve(sc);
        assert!(!s.can_cast("Test Sketch"));
    }
}

#[test]
fn reject_unsupported_exile_scope() {
    for bad in [
        HUNT.replace("MayPlayIgnoreType$ True", "MayPlayIgnoreType$ False"),
        HUNT.replace("Card.IsRemembered", "Creature.IsRemembered"),
        HUNT.replace("AffectedZone$ Exile", "AffectedZone$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-837. See docs/rules-notes/d837-exile-color.md.
fn spend_color(cast_only: bool) -> String {
    let s = HUNT.replace("MayPlayIgnoreType", "MayPlayIgnoreColor").replace(
        "Oracle:Text.",
        "Oracle:Exile the top card of target opponent's library. Until the end of your next turn, you may play that card and spend mana as though it were mana of any color to cast it.",
    );
    if cast_only {
        s.replace("Card.IsRemembered", "Card.IsRemembered+nonLand")
            .replace("you may play", "you may cast")
    } else {
        s
    }
}

#[test]
fn cr_609_4b_any_color_preserves_the_colorless_symbol_and_real_payment() {
    use engine_core::mana::ManaType::Colorless;
    for cast_only in [true, false] {
        let text = spend_color(cast_only);
        for resources in [
            ["Forest", "Forest"],
            ["Test Bleak Hill", "Forest"],
            ["Test Bleak Hill", "Test Bleak Hill"],
            ["Test Bleak Hill", "Test Vault"],
        ] {
            let mut sc = scene(&text);
            sc.cards(A, Battlefield, &resources);
            let mut s = resolve(sc);
            let exile = s.find(B, Exile, "Test Sketch").unwrap();
            let ordinary = s.find(A, Hand, "Test Sketch").unwrap();
            assert!(!offered(&s, ordinary));
            let allowed =
                resources.contains(&"Test Bleak Hill") && !resources.contains(&"Test Vault");
            assert_eq!(offered(&s, exile), allowed, "{resources:?}");
            if !allowed {
                continue;
            }
            s.pick("cast exiled card", |_, o| {
                *o == OptionDesc::CastSpell { card: exile }
            });
            let mark = s.events.len();
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut replay] {
                g.pay().pass_all();
                assert_eq!(g.st.player(A).life, 22);
                assert!(g.find(B, Graveyard, "Test Sketch").is_some());
                assert!(g.events.iter().any(|e|matches!(e,Event::ManaPaid{player:A,mana,..}
                    if mana.len()==2 && mana.contains(&Colorless) && mana.contains(&Green)==resources.contains(&"Forest"))));
            }
            assert_eq!(&s.events[mark..], &replay.events);
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
        }
    }
}

#[test]
fn cr_305_2_a_cast_permission_does_not_allow_land_plays() {
    for cast_only in [true, false] {
        let mut sc = scene(&spend_color(cast_only));
        sc.card(B, Library, "Mountain");
        let s = resolve(sc);
        let exiled = s.find(B, Exile, "Mountain").unwrap();
        assert_eq!(
            s.has(|_, o| *o == OptionDesc::PlayLand { card: exiled }),
            !cast_only
        );
    }
}

#[test]
fn ambiguous_or_broader_color_permissions_stay_blocked() {
    let x = spend_color(false);
    for bad in [
        x.replace("MayPlayIgnoreColor$ True", "MayPlayIgnoreColor$ False"),
        x.replace(
            "MayPlayIgnoreColor$ True",
            "MayPlayIgnoreColor$ True | MayPlayIgnoreType$ True",
        ),
        x.replace("Card.IsRemembered", "Creature.IsRemembered"),
        x.replace("AffectedZone$ Exile", "AffectedZone$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
