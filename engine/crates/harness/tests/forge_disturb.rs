//! D-237. Invented Forge scripts. See docs/rules-notes/d237-disturb.md.

use card_model::{CardType, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const FRONT: &str = "Test Starlit Gardener";
const BACK: &str = "Test Wayward Flame";
const WALKER: &str = "Name:Test Starlit Gardener\nManaCost:3 G\nTypes:Creature Human\nPT:2/3\nK:Disturb:1 U\n\
    AlternateMode:DoubleFaced\nOracle:Disturb {1}{U}\n\nALTERNATE\n\n\
    Name:Test Wayward Flame\nManaCost:no cost\nColors:blue\nTypes:Creature Spirit\nPT:3/1\nK:Flying\n\
    R:Event$ Moved | ValidCard$ Card.Self | Destination$ Graveyard | ReplaceWith$ Exile | Description$ Text.\n\
    SVar:Exile:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\n\
    Oracle:Flying\\nIf this creature would be put into a graveyard from anywhere, exile it instead.";
const AURA: &str = "Name:Test Dreaming Leaf\nManaCost:G\nTypes:Creature Plant\nPT:1/1\nK:Disturb:U\n\
    AlternateMode:DoubleFaced\nOracle:Disturb {U}\n\nALTERNATE\n\n\
    Name:Test Quiet Memory\nManaCost:no cost\nColors:blue\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
    R:Event$ Moved | ValidCard$ Card.Self | Destination$ Graveyard | ReplaceWith$ Exile | Description$ Text.\n\
    SVar:Exile:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\n\
    Oracle:Enchant creature\\nIf this Aura would be put into a graveyard from anywhere, exile it instead.";
const KILL: &str = "Name:Test Banish Dream\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Forbid Dream\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Dismiss Spirit\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Dream Mirror\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";

fn scene(extra: &[&str]) -> Scenario {
    let mut scripts = vec![WALKER, AURA, KILL, COUNTER, BOUNCE, MIRROR];
    scripts.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&scripts, &[]),
        237,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

#[test]
fn only_the_back_is_cast_from_the_graveyard_and_the_card_keeps_front_mana_value() {
    let mut sc = scene(&[]);
    let lands = sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    let old = sc.card(P0, Zone::Graveyard, FRONT);
    sc.card(P0, Zone::Hand, KILL_NAME);
    let mut s = Script::new(sc.build());
    assert_eq!(s.name(old), FRONT);
    assert!(!s.can_cast(FRONT) && !s.can_cast_with(FRONT));
    assert!(s.can_cast_with(BACK));
    s.cast_with(BACK).pay();
    assert!(lands.iter().all(|id| s.st.object(*id).tapped));
    let spell = s.st.stack[0].id;
    let c = chars(&s.st, spell);
    assert_eq!(c.name, BACK);
    assert_eq!(c.mana_cost, None);
    assert_eq!(c.mana_value(), 4);
    assert!(c.has(Keyword::Flying));
    assert_eq!(player_view(&s.st, P1).stack[0].name, BACK);
    assert_eq!(s.st.object(spell).face, 1);
    assert_eq!(
        s.st.object(spell).arrived.cast.unwrap().from,
        Zone::Graveyard
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::ManaPaid { amount: 2, .. })),
        1
    );
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pass_all();
        let spirit = g.find(P0, Zone::Battlefield, BACK).unwrap();
        assert_eq!(g.st.object(spirit).face, 1);
        assert_eq!(g.st.object(spirit).transforms, 0);
        assert_eq!(chars(&g.st, spirit).mana_value(), 4);
        assert!(chars(&g.st, spirit).has(Keyword::Flying));
        g.cast(KILL_NAME).target_object(spirit).pay().pass_all();
        assert!(g.find(P0, Zone::Exile, FRONT).is_some());
        assert!(!g.can_cast_with(BACK));
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

const KILL_NAME: &str = "Test Banish Dream";

#[test]
fn front_and_back_have_separate_replacements_while_countered_or_bounced() {
    for ordinary in [true, false] {
        let mut sc = scene(&[]);
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Island", "Island", "Forest", "Forest"],
        );
        sc.card(
            P0,
            if ordinary {
                Zone::Hand
            } else {
                Zone::Graveyard
            },
            FRONT,
        );
        sc.card(P0, Zone::Hand, "Test Forbid Dream");
        let mut s = Script::new(sc.build());
        if ordinary {
            assert!(s.can_cast(FRONT) && !s.can_cast_with(BACK));
            s.cast(FRONT).pay();
        } else {
            s.cast_with(BACK).pay();
        }
        let id = s.st.stack[0].id;
        s.cast("Test Forbid Dream")
            .target_object(id)
            .pay()
            .pass_all();
        assert!(
            s.find(
                P0,
                if ordinary {
                    Zone::Graveyard
                } else {
                    Zone::Exile
                },
                FRONT
            )
            .is_some()
        );
    }
    let mut sc = scene(&[]);
    sc.cards(P0, Zone::Battlefield, &["Island"; 2]);
    sc.card(P0, Zone::Graveyard, FRONT);
    sc.card(P0, Zone::Hand, "Test Dismiss Spirit");
    let mut s = Script::new(sc.build());
    s.cast_with(BACK)
        .pay()
        .pass_all()
        .cast("Test Dismiss Spirit")
        .target(BACK)
        .pay()
        .pass_all();
    assert!(s.find(P0, Zone::Hand, FRONT).is_some());
    assert!(s.st.zones.exile.is_empty());
}

#[test]
fn an_aura_back_requires_a_target_and_exiles_on_fizzle_or_detachment() {
    for when in 0..3 {
        let mut sc = scene(&[]);
        sc.card(P0, Zone::Battlefield, "Island");
        sc.card(P0, Zone::Hand, KILL_NAME);
        sc.card(P0, Zone::Graveyard, "Test Dreaming Leaf");
        if when != 0 {
            sc.card(P1, Zone::Battlefield, FRONT);
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Quiet Memory"), when != 0);
        if when == 0 {
            continue;
        }
        s.cast_with("Test Quiet Memory");
        assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
        s.target(FRONT).pay();
        let spell = s.st.stack[0].id;
        assert!(chars(&s.st, spell).is(CardType::Enchantment));
        if when == 2 {
            s.pass_all();
            let aura = s.find(P0, Zone::Battlefield, "Test Quiet Memory").unwrap();
            assert_eq!(
                s.st.object(aura).attached_to,
                s.find(P1, Zone::Battlefield, FRONT)
            );
        }
        s.cast(KILL_NAME).target(FRONT).pay().pass_all();
        if when == 1 {
            s.pass_all();
        }
        assert!(s.find(P0, Zone::Exile, "Test Dreaming Leaf").is_some());
        assert!(s.find(P1, Zone::Graveyard, FRONT).is_some());
    }
}

#[test]
fn an_independent_permission_or_prohibition_uses_the_face_to_be_cast() {
    let ban = "Name:Test Spirit Lock\nManaCost:0\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Card.nonCreature | Caster$ Player | Description$ Text.\nOracle:Text.";
    let allow = "Name:Test Return Ticket\nManaCost:0\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Creature.YouOwn | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\nOracle:Text.";
    let mut sc = scene(&[ban, allow]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &[
            "Test Return Ticket",
            "Test Spirit Lock",
            "Island",
            "Island",
            "Forest",
            "Forest",
        ],
    );
    sc.card(P1, Zone::Battlefield, FRONT);
    sc.cards(P0, Zone::Graveyard, &[FRONT, "Test Dreaming Leaf"]);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast(FRONT) && s.can_cast_with(BACK));
    assert!(!s.can_cast_with(FRONT));
    assert!(s.can_cast("Test Dreaming Leaf"));
    assert!(!s.can_cast_with("Test Quiet Memory"));
    s.cast(FRONT).pay().pass_all();
    assert!(s.find(P0, Zone::Battlefield, FRONT).is_some());
}

#[test]
fn copy_of_the_permanent_spell_is_double_faced_and_resolves_back_face_up() {
    let mut sc = scene(&[]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Island", "Test Dream Mirror"],
    );
    sc.card(P0, Zone::Graveyard, FRONT);
    let mut s = Script::new(sc.build());
    s.cast_with(BACK).pay();
    let spell = s.st.stack[0].id;
    s.activate("Test Dream Mirror")
        .target_object(spell)
        .pay()
        .pass_all();
    let copy = s.st.stack.last().unwrap().id;
    assert_ne!(copy, spell);
    assert_eq!(s.name(copy), BACK);
    assert_eq!(s.st.object(copy).face, 1);
    s.pass_all();
    let token = s.find(P0, Zone::Battlefield, BACK).unwrap();
    assert!(s.st.object(token).is_token);
    assert_eq!(s.st.object(token).face, 1);
    assert_eq!(s.st.object(token).arrived.cast, None);
    s.pass_all();
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|id| s.name(**id) == BACK)
            .count(),
        2
    );
}

#[test]
fn invalid_layouts_costs_and_front_face_permissions_are_blocked() {
    for bad in [
        WALKER.replace("DoubleFaced","Modal"),
        WALKER.replace("Disturb:1 U","Disturb:X"),
        WALKER.replace("Disturb:1 U","Disturb:1 B"),
        WALKER.replace("Disturb:1 U","Disturb:1 U\nK:Disturb:1 U"),
        WALKER.replace("Disturb:1 U","Disturb:1 U PayLife<2>"),
        "Name:Test Single Spirit\nManaCost:G\nTypes:Creature Spirit\nPT:2/2\nK:Disturb:U\nOracle:Disturb {U}".into()
    ] { assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");}
}

#[test]
fn use_flash_only_on_the_prospective_spell_and_require_the_disturb_mana() {
    let front_flash = WALKER.replace("K:Disturb:", "K:Flash\nK:Disturb:");
    let back_flash = WALKER.replace("K:Flying", "K:Flash\nK:Flying");
    for (script, lands, ok) in [
        (&front_flash, 2, false),
        (&back_flash, 1, false),
        (&back_flash, 2, true),
    ] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[script], &[]),
            237,
        );
        sc.turn(P1, Step::PrecombatMain);
        sc.cards(P0, Zone::Battlefield, &["Island"; 2][..lands]);
        let id = sc.card(P0, Zone::Graveyard, FRONT);
        let mut s = Script::new(sc.build());
        s.pass();
        assert_eq!(s.who(), P0);
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::CastWith{card,face:1,..} if *card==id)),
            ok
        );
        assert!(!s.has(|_, o| matches!(
            o,
            OptionDesc::CastWith { face: 0, .. } | OptionDesc::CastFace { .. }
        )));
    }
}
