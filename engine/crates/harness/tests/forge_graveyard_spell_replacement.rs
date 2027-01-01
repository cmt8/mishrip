//! D-867. See docs/rules-notes/d867-graveyard-spell-replacement.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Test Violet Watcher";
const SPELL: &str = "Test Night Study";
const RULE: &str = "Name:Test Violet Watcher\nManaCost:3 U\nTypes:Creature Wizard\nPT:1/1\n\
 S:Mode$ Continuous | Affected$ Instant.YouCtrl,Sorcery.YouCtrl | Condition$ PlayerTurn | ReplaceGraveyard$ Exile | MayPlay$ True | MayPlayLimit$ 1 | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\nOracle:Text.";
const STUDY: &str = "Name:Test Night Study\nManaCost:U\nTypes:Instant\nA:SP$ Draw | SpellDescription$ Text.\nOracle:Text.";
const RITE: &str = "Name:Test Blue Rite\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Sending Home\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | TargetType$ Spell | ValidTgts$ Card | Origin$ Stack | Destination$ Hand | TgtZone$ Stack | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Witch Hunt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Close Vault\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const TWIN: &str = "Name:Test Ink Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
const MODAL: &str = "Name:Test Shelf Elf\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Unbind\nManaCost:0\nTypes:Instant\nA:SP$ Draw | SpellDescription$ Text.\nOracle:Text.";
const FLASH: &str = "Name:Test Old Path\nManaCost:0\nTypes:Instant\nK:Flashback:G\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.\\nFlashback {G}";
fn scene(rule: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[rule, STUDY, RITE, BOUNCE, KILL, DENY, TWIN, MODAL, FLASH],
            &[],
        ),
        867,
    );
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, HOST);
    sc
}
fn options(s: &Script) -> Vec<(ObjectId, u8)> {
    s.options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::ZoneCast { card, face, .. } = o {
                Some((*card, *face))
            } else {
                None
            }
        })
        .collect()
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "graveyard cast",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==id),
    );
}

// CR 601.2, 601.3, 712.8 (2026-11-06).
#[test]
fn check_timing_color_price_and_face_for_your_own_graveyard() {
    let mut sc = scene(RULE);
    let modal = sc.card(A, Graveyard, "Test Shelf Elf");
    sc.card(A, Graveyard, SPELL);
    sc.card(A, Graveyard, HOST);
    sc.card(B, Graveyard, "Test Blue Rite");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, HOST).unwrap())).join(" ");
    assert!(
        text.contains("your turn")
            && text.contains("instant or sorcery spell from your graveyard")
            && text.contains("exile it instead"),
        "{text}"
    );
    assert_eq!(options(&s), [(modal, 1)]);
    cast(&mut s, modal);
    assert!(s.st.stack[0].alt.is_none());
    s.pass_all();
    assert!(s.find(A, Exile, "Test Shelf Elf").is_some());
    assert!(s.find(A, Hand, "Island").is_some());

    for active in [A, B] {
        let mut sc = scene(RULE);
        sc.turn(active, Step::Upkeep);
        sc.card(A, Battlefield, "Island");
        let instant = sc.card(A, Graveyard, SPELL);
        sc.card(A, Graveyard, "Test Blue Rite");
        let mut s = Script::new(sc.build());
        if active == A {
            assert_eq!(options(&s), [(instant, 0)]);
        } else {
            s.pass();
            assert!(options(&s).is_empty());
        }
    }
}

// CR 400.7, 614.1. Once the cast succeeds, removing the
// granting source does not remove the replacement.
#[test]
fn resolving_and_countering_exile_the_spell_after_the_source_leaves() {
    for counter in [false, true] {
        let mut sc = scene(RULE);
        let id = sc.card(A, Graveyard, SPELL);
        sc.card(A, Battlefield, "Island");
        sc.cards(B, Hand, &["Test Witch Hunt", "Test Close Vault"]);
        let mut s = Script::new(sc.build());
        cast(&mut s, id);
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pay()
            .pass()
            .cast("Test Witch Hunt")
            .target(HOST)
            .pass_all();
        assert!(s.find(A, Graveyard, HOST).is_some());
        if counter {
            s.pass().cast("Test Close Vault").target(SPELL);
        }
        s.pass_all();
        assert!(s.find(A, Exile, SPELL).is_some());
        assert_eq!(s.find(A, Hand, "Island").is_some(), !counter);
    }
}

// CR 400.7, 707.10. A copy has no replacement and a spell returned
// to hand can reach the graveyard when cast again.
#[test]
fn exclude_other_destinations_copies_and_later_casts() {
    let mut sc = scene(RULE);
    let id = sc.card(A, Graveyard, "Test Blue Rite");
    sc.cards(A, Hand, &["Test Ink Mirror", "Test Sending Home"]);
    let mut s = Script::new(sc.build());
    cast(&mut s, id);
    s.cast("Test Ink Mirror")
        .target("Test Blue Rite")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 43);
    s.cast("Test Sending Home")
        .target("Test Blue Rite")
        .pass_all();
    assert!(s.find(A, Hand, "Test Blue Rite").is_some());
    s.cast("Test Blue Rite").pass_all();
    assert!(s.find(A, Graveyard, "Test Blue Rite").is_some());
    assert_eq!(s.st.player(A).life, 46);
    assert!(s.st.zones.exile.is_empty());
    assert!(options(&s).is_empty());
}

// CR 601.2a–b. A separately chosen flashback price does not use
// an allowance. Each source independently refreshes on a new turn.
#[test]
fn independent_sources_flashback_and_turn_boundaries() {
    let mut sc = scene(RULE);
    sc.cards(A, Battlefield, &[HOST, "Forest"]);
    sc.card(A, Graveyard, "Test Old Path");
    let first = sc.card(A, Graveyard, "Test Blue Rite");
    let second = sc.card(A, Graveyard, "Test Blue Rite");
    sc.card(A, Graveyard, "Test Blue Rite");
    sc.card(B, Hand, "Test Close Vault");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Old Path").pay().pass_all();
    assert_eq!(options(&s).len(), 6);
    cast(&mut s, first);
    s.pass()
        .cast("Test Close Vault")
        .target("Test Blue Rite")
        .pass_all();
    assert_eq!(options(&s).len(), 2);
    cast(&mut s, second);
    s.pass_all();
    assert!(options(&s).is_empty());
    let turn = s.st.turn.turn_number;
    for _ in 0..120 {
        if s.st.turn.turn_number > turn
            && s.st.turn.active == A
            && s.st.turn.step == Step::PrecombatMain
        {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(options(&s).len(), 2);
}

#[test]
fn reject_unsupported_cast_and_replacement_scopes() {
    for bad in [
        RULE.replace("PlayerTurn", "NotPlayerTurn"),
        RULE.replace("Instant.YouCtrl", "Instant.OppCtrl"),
        RULE.replace("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Hand"),
        RULE.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        RULE.replace("AffectedZone$ Graveyard", "AffectedZone$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// CR 601.2f–i. Losing the source to a mana ability does not
// retroactively annul the permission or its replacement.
#[test]
fn sacrifice_the_granting_permanent_during_payment() {
    let rule=RULE.replace("Oracle:Text.","A:AB$ Mana | Cost$ Sac<1/CARDNAME/this creature> | Produced$ U | SpellDescription$ Text.\nOracle:Text.");
    let mut sc = scene(&rule);
    let card = sc.card(A, Graveyard, SPELL);
    let mut s = Script::new(sc.build());
    cast(&mut s, card);
    s.pay();
    assert!(s.find(A, Graveyard, HOST).is_some());
    s.pass_all();
    assert!(s.find(A, Exile, SPELL).is_some());
}

// D-645. The resolving trigger grants a turn-long permission to the
// caster. The source is gone before a player can make use of it.
const CURATOR: &str = "Name:Test Open Archive\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Open | TriggerDescription$ Text.\n\
SVar:Open:DB$ Effect | ReplacementEffects$ Redirect | StaticAbilities$ Permit | SubAbility$ Leave | Ultimate$ True\n\
SVar:Permit:Mode$ Continuous | Affected$ Card.Instant,Card.Sorcery | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\n\
SVar:Redirect:Event$ Moved | ValidLKI$ Card.CastSa Spell.MayPlaySource | Origin$ Stack | Destination$ Graveyard | ReplaceWith$ Out\n\
SVar:Out:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ Stack | Destination$ Exile\n\
SVar:Leave:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile\nOracle:Text.";
fn archive() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CURATOR, STUDY, RITE, DENY, MODAL, BOUNCE, RULE], &[]),
        645,
    );
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Open Archive");
    sc
}
#[test]
fn recast_multiple_spells_from_both_graveyards_and_exile_only_those_cast_this_way() {
    let mut sc = archive();
    let mine = sc.card(A, Graveyard, "Test Blue Rite");
    let other = sc.card(B, Graveyard, "Test Blue Rite");
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, SPELL);
    sc.card(B, Graveyard, HOST);
    sc.card(B, Hand, "Test Close Vault");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Open Archive").unwrap())).join(" ");
    assert!(
        text.contains("from any graveyard") && text.contains("exile it instead"),
        "{text}"
    );
    s.cast("Test Open Archive").pass_all().pass_all();
    assert!(s.find(A, Exile, "Test Open Archive").is_some());
    assert_eq!(options(&s), [(mine, 0), (other, 0)]);
    cast(&mut s, other);
    assert_eq!(s.st.stack[0].controller, A);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(s.find(B, Exile, "Test Blue Rite").is_some());
    cast(&mut s, mine);
    s.pass();
    assert!(options(&s).is_empty());
    s.cast("Test Close Vault")
        .target("Test Blue Rite")
        .pass_all();
    assert!(s.find(A, Exile, "Test Blue Rite").is_some());
    assert_eq!(
        s.count(|e| matches!(e,engine_core::Event::ZoneCastChosen{player,..} if *player==A)),
        2
    );
    assert!(s.find(B, Graveyard, "Test Close Vault").is_some());
    s.cast(SPELL).pay().pass_all();
    assert!(s.find(A, Graveyard, SPELL).is_some());
    assert!(!options(&s).iter().any(|(id, _)| s.name(*id) == SPELL));
}
#[test]
fn new_graveyard_cards_are_available_until_cleanup_with_normal_timing_and_costs() {
    let mut sc = archive();
    sc.cards(A, Battlefield, &["Island", "Island"]);
    sc.card(A, Hand, SPELL);
    let rite = sc.card(B, Graveyard, "Test Blue Rite");
    let modal = sc.card(B, Graveyard, "Test Shelf Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Open Archive").pass_all().pass_all();
    assert!(options(&s).contains(&(modal, 1)) && !options(&s).contains(&(modal, 0)));
    s.cast(SPELL).pay();
    assert!(!options(&s).contains(&(rite, 0)));
    s.pass_all();
    let id = s.find(A, Graveyard, SPELL).unwrap();
    assert!(options(&s).contains(&(id, 0)));
    cast(&mut s, id);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pay().pass_all();
        assert!(g.find(A, Exile, SPELL).is_some());
        assert!(options(g).contains(&(rite, 0)));
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    for _ in 0..100 {
        if s.st.turn.active == B && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(s.st.turn.active, B);
    s.pass();
    assert!(options(&s).is_empty());
}
#[test]
fn reject_unscoped_stack_replacements_and_permanent_or_limited_grants() {
    for bad in [
        CURATOR.replace("Card.CastSa Spell.MayPlaySource", "Card"),
        CURATOR.replace("Origin$ Stack", "Origin$ Hand"),
        CURATOR.replace("MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 1"),
        CURATOR.replace("Ultimate$ True", "Duration$ Permanent"),
        CURATOR.replace("Defined$ ReplacedCard", "Defined$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
