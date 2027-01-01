//! D-862. See docs/rules-notes/d862-creature-graveyard.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Crypt Guide";
const GUIDE: &str = "Name:Test Crypt Guide\nManaCost:3 G\nTypes:Creature Elf\nPT:2/3\n\
 A:AB$ Effect | ActivationLimit$ 1 | Cost$ Discard<1/Card> | StaticAbilities$ Gate | SpellDescription$ Text.\n\
 SVar:Gate:Mode$ Continuous | AffectedZone$ Graveyard | Affected$ Creature.nonLand+YouCtrl | MayPlayLimit$ 1 | MayPlay$ True\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.!token+YouCtrl+!wasCastFromYourHandByYou | TriggerZones$ Battlefield | Execute$ Rush | TriggerDescription$ Text.\n\
 SVar:Rush:DB$ Pump | Defined$ TriggeredCard | Duration$ UntilYourNextTurn | KW$ Haste\nOracle:Text.";
const DEER: &str =
    "Name:Test Swift Deer\nManaCost:G\nTypes:Creature Elk\nPT:2/2\nK:Flash\nOracle:Flash";
const RAT: &str = "Name:Test Young Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/1\nOracle:";
const TWO: &str = "Name:Test Bog Message\nManaCost:0\nTypes:Sorcery\nA:SP$ Draw | SpellDescription$ Text.\nAlternateMode:Modal\nOracle:Text.\n\nALTERNATE\n\n\
 Name:Test Bog Snake\nManaCost:0\nTypes:Creature Snake\nPT:1/2\nOracle:";
const KILL: &str = "Name:Test Guide Hunt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Seal Vault\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Vault Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target activated ability.";

const RETURN: &str = "Name:Test Open Vault\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, DEER, RAT, TWO, KILL, DENY, MIRROR, RETURN], &[]),
        862,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Young Rat");
    sc
}
fn activate(s: &mut Script) {
    s.activate(NAME);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.pick(
        "discard",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Young Rat"),
    )
    .pay();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
}
fn options(s: &Script) -> Vec<(ObjectId, u8)> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast { card, face, .. } => Some((*card, *face)),
            _ => None,
        })
        .collect()
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "graveyard",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==id),
    )
    .pay();
}
fn next_turn(s: &mut Script, p: PlayerId) {
    for _ in 0..32 {
        if s.st.turn.active == p {
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    panic!("didn't reach the next turn");
}

// CR 601.3e, 602.5b, 611.2c (2026-11-06).
#[test]
fn only_legal_creature_faces_and_one_use_even_if_countered() {
    let mut sc = scene();
    let modal = sc.card(A, Graveyard, "Test Bog Message");
    sc.card(A, Graveyard, "Test Swift Deer"); // no green mana
    sc.card(B, Graveyard, "Test Young Rat");
    sc.card(B, Hand, "Test Seal Vault");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("cast one creature spell from your graveyard this turn")
            && text.contains("if you didn't cast it from your hand")
            && text.contains("until your next turn"),
        "{text}"
    );
    assert!(options(&s).is_empty());
    activate(&mut s);
    s.pass_all();
    let rat = s.find(A, Graveyard, "Test Young Rat").unwrap();
    assert_eq!(options(&s), [(modal, 1), (rat, 0)]);
    assert_eq!(player_view(&s.st, B).lasting.len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        cast(g, modal);
        assert_eq!(
            g.count(|e| matches!(e, Event::ZoneCastChosen { player: A, .. })),
            1
        );
        assert!(player_view(&g.st, B).lasting.is_empty());
        g.pass()
            .cast("Test Seal Vault")
            .target("Test Bog Snake")
            .pass_all();
        assert!(g.find(A, Graveyard, "Test Bog Message").is_some());
        assert!(options(g).is_empty());
        assert!(!g.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

// CR 113.7a, 611.2a (2026-11-06).
#[test]
fn removing_the_source_leaves_the_permission_and_the_discarded_card_available() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Guide Hunt");
    let mut s = Script::new(sc.build());
    activate(&mut s);
    s.pass()
        .cast("Test Guide Hunt")
        .target(NAME)
        .pass_all()
        .pass_all();
    let rat = s.find(A, Graveyard, "Test Young Rat").unwrap();
    cast(&mut s, rat);
    s.pass_all();
    let new = s.find(A, Battlefield, "Test Young Rat").unwrap();
    assert!(!chars(&s.st, new).has(Keyword::Haste));
    assert!(options(&s).is_empty());
}

// CR 707.10. Two resolutions grant two casts, neither source is required again.
#[test]
fn copied_abilities_each_allow_an_independent_cast() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Vault Echo");
    let old = sc.card(A, Graveyard, "Test Young Rat");
    let mut s = Script::new(sc.build());
    activate(&mut s);
    let activation = s.st.stack.last().unwrap().id;
    s.cast("Test Vault Echo")
        .target_object(activation)
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(player_view(&s.st, A).lasting.len(), 2);
    assert_eq!(options(&s).len(), 2);
    cast(&mut s, old);
    s.pass_all().pass_all();
    let [(second, _)] = options(&s)[..] else {
        panic!("one remaining cast")
    };
    cast(&mut s, second);
    s.pass_all().pass_all();
    assert!(options(&s).is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::ZoneCastChosen { .. })), 2);
}

// CR 400.7d, 603.4, 611.2a (2026-11-06).
#[test]
fn a_hand_cast_skips_haste_and_keeps_the_graveyard_choice() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Young Rat");
    let mut s = Script::new(sc.build());
    activate(&mut s);
    s.pass_all();
    s.cast("Test Young Rat").pass_all();
    assert!(s.st.stack.is_empty());
    let first = s.find(A, Battlefield, "Test Young Rat").unwrap();
    let rat = s.find(A, Graveyard, "Test Young Rat").unwrap();
    cast(&mut s, rat);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let last = *s.st.zones.battlefield.last().unwrap();
    assert!(!chars(&s.st, first).has(Keyword::Haste));
    assert!(chars(&s.st, last).has(Keyword::Haste));
    next_turn(&mut s, B);
    assert!(chars(&s.st, last).has(Keyword::Haste));
    next_turn(&mut s, A);
    assert!(!chars(&s.st, last).has(Keyword::Haste));
}

// CR 117.1a, 514.2, 702.8. The allowance leaves timing intact.
#[test]
fn opponents_turn_and_expiry() {
    let mut sc = scene();
    sc.turn(B, Step::PostcombatMain);
    sc.card(A, Battlefield, "Forest");
    let deer = sc.card(A, Graveyard, "Test Swift Deer");
    let mut s = Script::new(sc.build());
    s.pass();
    activate(&mut s);
    s.pass_all().pass();
    assert_eq!(options(&s), [(deer, 0)]);
    next_turn(&mut s, A);
    assert!(options(&s).is_empty());
    assert!(player_view(&s.st, A).lasting.is_empty());
}

// CR 400.7d, 603.4. An uncast creature satisfies the negative test.
#[test]
fn an_uncast_return_also_gets_haste() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Open Vault");
    let card = sc.card(A, Graveyard, "Test Young Rat");
    let mut s = Script::new(sc.build());
    s.cast("Test Open Vault")
        .target_object(card)
        .pass_all()
        .pass_all();
    let rat = s.find(A, Battlefield, "Test Young Rat").unwrap();
    assert!(chars(&s.st, rat).has(Keyword::Haste));
}

#[test]
fn reject_changes_to_duration_limits_or_filters() {
    for bad in [
        GUIDE.replace("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        GUIDE.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
        GUIDE.replace(
            "StaticAbilities$ Gate",
            "StaticAbilities$ Gate | Duration$ Permanent",
        ),
        GUIDE.replace("Creature.nonLand+YouCtrl", "Creature.nonLand+OppCtrl"),
        GUIDE.replace(
            "!wasCastFromYourHandByYou",
            "!wasCastFromYourHandByOpponent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
