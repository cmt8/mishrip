//! D-2284. See docs/rules-notes/d2284-fixed-copy-cast.md.
use card_model::{AbilityDef, AltKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TOOL: &str = "Name:Test River Quill\nManaCost:1\nTypes:Artifact Equipment\nK:Job select\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddToughness$ 1 | AddType$ Wizard | AddTrigger$ Raid | Description$ Text.\n\
SVar:Raid:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Remove | TriggerDescription$ Text.\n\
SVar:Remove:DB$ ChangeZone | DefinedPlayer$ You | Origin$ Graveyard | Destination$ Exile | ChangeNum$ 1 | TargetMin$ 0 | TargetMax$ 1 | ValidTgts$ Instant,Sorcery | TargetsWithDefinedController$ TriggeredDefendingPlayer | RememberChanged$ True | SubAbility$ Imitate\n\
SVar:Imitate:DB$ Play | Defined$ Remembered | CopyCard$ True | ValidSA$ Spell | Optional$ True | Controller$ You | PlayCost$ 2 | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nK:Equip:1\nOracle:Text.";
const HERO: (&str, &str) = (
    "c_1_1_hero",
    "Name:Test Reed Hero\nManaCost:no cost\nTypes:Creature Hero\nPT:1/1\nOracle:",
);
const FOX: &str = "Name:Test Reed Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const WALKER: &str = "Name:Test Reed Guide\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TOLL: &str = "Name:Test Reed Gift\nManaCost:5 R\nTypes:Sorcery\n\
A:SP$ GainLife | Cost$ 5 R PayLife<2> | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const VARIABLE: &str = "Name:Test Reed Gift\nManaCost:X R\nTypes:Instant\n\
S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.\n\
A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const BANISH: &str = "Name:Test Reed Theft\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const SMASH: &str = "Name:Test Reed Rust\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn raid(spell: &str, lands: usize, attack_walker: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TOOL, FOX, WALKER, spell, BANISH, SMASH], &[HERO]),
        2284,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Reed Fox");
    let tool = sc.card(A, Battlefield, "Test River Quill");
    sc.attach(tool, attacker);
    sc.cards(A, Battlefield, &vec!["Forest"; lands]);
    sc.cards(A, Hand, &["Test Reed Theft", "Test Reed Rust"]);
    let planeswalker = sc.card(B, Battlefield, "Test Reed Guide");
    sc.counters(planeswalker, card_model::CounterKind::LOYALTY, 3);
    sc.card(A, Graveyard, "Test Reed Gift");
    sc.card(C, Graveyard, "Test Reed Gift");
    sc.card(B, Graveyard, "Test Reed Fox");
    let id = sc.card(B, Graveyard, "Test Reed Gift");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(tool)).join(" ");
    assert!(words.contains("cast the copy by paying {2}"), "{words}");
    let attack = if attack_walker {
        OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker,
        }
    } else {
        OptionDesc::Attack {
            attacker,
            defender: B,
        }
    };
    s.pass_all().pick("attack", |_, o| *o == attack);
    assert_eq!(s.who(), A);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(id)
        }]
    );
    (s, id)
}

#[test]
fn price_belongs_to_the_trigger_after_the_equipment_leaves() {
    let (mut s, id) = raid(TOLL, 2, true);
    s.target_object(id)
        .cast("Test Reed Rust")
        .target("Test River Quill")
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test River Quill").is_some());
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    assert_eq!(s.who(), A);
    let [
        OptionDesc::CastWith {
            card,
            face: 0,
            ability,
        },
    ] = s.options()
    else {
        panic!("expected only the fixed price")
    };
    assert!(s.st.object(*card).spell_copy);
    assert!(
        matches!(s.st.catalog.ability(*ability),AbilityDef::AlternativeCost(alt) if alt.kind==AltKind::FixedSpellPrice)
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0])).pay();
        assert_eq!(g.st.player(A).life, 38);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
        assert_eq!(g.st.zones.exile.len(), 1);
        assert!(g.find(B, Exile, "Test Reed Gift").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn only_the_fixed_price_is_available_and_x_is_zero() {
    for lands in [1, 3] {
        let (mut s, id) = raid(VARIABLE, lands, false);
        s.target_object(id).pass_all();
        if lands == 3 {
            assert!(matches!(s.options(), [OptionDesc::CastWith { .. }]));
            s.respond(Response::Pick(vec![0])).pay().pass_all();
        }
        assert_eq!(s.st.player(A).life, 40);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.exile.len(), 1);
        assert!(s.find(B, Exile, "Test Reed Gift").is_some());
        assert_eq!(s.st.player(A).cast_this_turn.len(), usize::from(lands == 3));
    }
}

#[test]
fn no_target_or_invalid_target_never_copies() {
    for remove in [false, true] {
        let (mut s, id) = raid(TOLL, 2, false);
        if remove {
            s.target_object(id)
                .cast("Test Reed Theft")
                .target_object(id)
                .pass_all()
                .pass_all();
        } else {
            s.respond(Response::Pick(vec![])).pass_all();
        }
        assert_eq!(s.count(|e| matches!(e, Event::CopiedInExile { .. })), 0);
        assert_eq!(s.st.zones.exile.len(), usize::from(remove));
    }
}

#[test]
fn declining_does_not_return_the_original() {
    let (mut s, id) = raid(TOLL, 2, false);
    s.target_object(id)
        .pass_all()
        .respond(Response::Pick(vec![]));
    assert_eq!(s.count(|e| matches!(e, Event::CopiedInExile { .. })), 1);
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(s.find(B, Exile, "Test Reed Gift").is_some());
}

#[test]
fn no_implicit_prices_or_unrelated_graveyard_permissions() {
    let plain = TOOL.replace("K:Job select\n", "");
    assert!(forge_test_blockers(&plain).is_empty());
    for (was, now) in [
        ("PlayCost$ 2", "PlayCost$ 2 U"),
        ("PlayCost$ 2", "PlayCost$ 0"),
        ("PlayCost$ 2", "WithoutManaCost$ True | PlayCost$ 2"),
        ("TargetMax$ 1", "TargetMax$ 2"),
        ("TriggeredDefendingPlayer", "You"),
        ("DefinedPlayer$ You", "DefinedPlayer$ Opponent"),
        ("CopyCard$ True", "CopyCard$ False"),
        ("ValidTgts$ Instant,Sorcery", "ValidTgts$ Card"),
    ] {
        assert!(
            !forge_test_blockers(&plain.replace(was, now)).is_empty(),
            "{now}"
        );
    }
}
