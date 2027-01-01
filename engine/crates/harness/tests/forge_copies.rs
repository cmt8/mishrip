//! Copies (D-074): token copies (Forge's `CopyPermanent`), permanents that enter as a copy
//! (`K:ETBReplacement:Copy` + `DB$ Clone`) or become one (`Clone`). Invented cards in
//! Forge's format, compiled the way real ones are, then played. Rules text:
//! docs/rules-notes/707-copies.md.

use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

/// Subtypes are known to the compiler from the type lines of the cards it compiles.
const TYPES: &str = "Name:Test Typeholder\n\
    ManaCost:no cost\n\
    Types:Land Island Swamp Mountain\n\
    Oracle:Text.";

fn scenario(cards: &[&str]) -> Scenario {
    let mut all = cards.to_vec();
    all.push(TYPES);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 31);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc
}

/// A card in Forge's format; its Oracle text is "Text." unless `rest` has an `Oracle:` line
/// (the compiler's Oracle guards read it).
fn creature(name: &str, cost: &str, types: &str, pt: &str, rest: &str) -> String {
    if rest.contains("Oracle:") {
        format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\nPT:{pt}\n{rest}")
    } else {
        format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\nPT:{pt}\n{rest}\nOracle:Text.")
    }
}

/// What the object is now: its name, power and toughness.
fn looks(s: &Script, id: ObjectId) -> (String, Option<i32>, Option<i32>) {
    let c = chars(&s.st, id);
    (c.name, c.power, c.toughness)
}

/// Every permanent on the battlefield whose current name is `name`.
fn named(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| chars(&s.st, id).name == name)
        .collect()
}

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.player(p).life
}

/// Answer everything with the least it allows (pass, pick nothing) until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("drive_until did not converge");
}

/// A 2/2 with "When this enters, you gain 3 life."
fn healer() -> String {
    creature(
        "Test Healer",
        "1 W",
        "Creature Cleric",
        "2/2",
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigGain | TriggerDescription$ When this enters, you gain 3 life.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 3",
    )
}

/// "{T}: Create a token that's a copy of target nonlegendary creature you control, except
/// it has haste."
fn mirror_goblin() -> String {
    creature(
        "Test Mirror Goblin",
        "2 R",
        "Creature Goblin",
        "2/2",
        "A:AB$ CopyPermanent | Cost$ T | ValidTgts$ Creature.nonLegendary+YouCtrl | TgtPrompt$ Select target nonlegendary creature you control | AddKeywords$ Haste | SpellDescription$ Create a token that's a copy of target nonlegendary creature you control, except it has haste.\n\
         Oracle:{T}: Create a token that's a copy of target nonlegendary creature you control, except it has haste.",
    )
}

fn activate_on(s: &mut Script, source: ObjectId, target: ObjectId) {
    s.pick(
        "activate",
        |_, o| matches!(o, OptionDesc::ActivateAbility { source: x, .. } if *x == source),
    );
    s.target_object(target);
    s.pay();
}

// ---------------------------------------------------------------------------------------
// Token copies.

// CR 707.2 (2026-11-06): the copy acquires the copiable values — name, types, power and
// toughness, abilities (its enters trigger triggers, CR 707.5) — but not counters or other
// effects. CR 707.9a: "except it has haste" is part of the copy. CR 111.2: the token is
// its creator's.
#[test]
fn cr_707_2_token_copy_has_the_copiable_values_and_the_exception() {
    let goblin = mirror_goblin();
    let healer = healer();
    let mut sc = scenario(&[&goblin, &healer]);
    let gob = sc.card(P0, Zone::Battlefield, "Test Mirror Goblin");
    let orig = sc.card(P0, Zone::Battlefield, "Test Healer");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    // A +1/+1 counter and a pump on the original are not copied.
    engine_core::actions::execute(
        &mut s.st,
        engine_core::actions::GameAction::PutCounters {
            object: orig,
            kind: card_model::CounterKind::PlusOne,
            n: 1,
        },
    );
    activate_on(&mut s, gob, orig);
    s.pass_all();
    // The token's enters trigger is on the stack: it resolves.
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    let healers = named(&s, "Test Healer");
    assert_eq!(healers.len(), 2, "the original and the token");
    let token = *healers.iter().find(|&&id| id != orig).unwrap();
    let o = s.st.object(token);
    assert!(o.is_token);
    assert_eq!(o.controller, P0);
    assert_eq!(looks(&s, token), ("Test Healer".into(), Some(2), Some(2)));
    assert_eq!(looks(&s, orig), ("Test Healer".into(), Some(3), Some(3)));
    let c = chars(&s.st, token);
    assert!(c.has(card_model::Keyword::Haste), "except it has haste");
    assert!(!chars(&s.st, orig).has(card_model::Keyword::Haste));
    assert_eq!(life(&s, P0), 43, "the copied enters trigger");
    assert!(s.count(|e| matches!(e, Event::BecameCopy { object, .. } if *object == token)) == 1);
}

// ---------------------------------------------------------------------------------------
// Entering as a copy.

/// "You may have this creature enter as a copy of any creature on the battlefield." (A
/// cheap one: {W}.)
fn test_clone() -> String {
    creature(
        "Test Clone",
        "W",
        "Creature Shapeshifter",
        "0/0",
        "K:ETBReplacement:Copy:DBCopy:Optional\n\
         SVar:DBCopy:DB$ Clone | Choices$ Creature.Other | SpellDescription$ You may have CARDNAME enter as a copy of any creature on the battlefield.\n\
         Oracle:You may have Test Clone enter as a copy of any creature on the battlefield.",
    )
}

fn choose_copy(s: &mut Script, of: ObjectId) {
    assert!(
        matches!(s.kind(), ChoiceKind::AsEnters { .. }),
        "asked as it enters: {:?}",
        s.kind()
    );
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: of });
}

// CR 707.5, 614.12a (2026-11-06): the choice is made as it enters, among the creatures on
// the battlefield; it enters as the copy — its copied enters trigger triggers. CR 707.2:
// counters on the original are not copied; the copy is still a card (not a token).
#[test]
fn cr_707_5_clone_enters_as_a_copy_and_its_enters_trigger_triggers() {
    let (clone, healer) = (test_clone(), healer());
    let mut sc = scenario(&[&clone, &healer]);
    sc.card(P0, Zone::Battlefield, "Plains");
    let orig = sc.card(P1, Zone::Battlefield, "Test Healer");
    sc.card(P0, Zone::Hand, "Test Clone");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    engine_core::actions::execute(
        &mut s.st,
        engine_core::actions::GameAction::PutCounters {
            object: orig,
            kind: card_model::CounterKind::PlusOne,
            n: 2,
        },
    );
    s.cast("Test Clone").pay().pass_all();
    assert_eq!(s.who(), P0);
    assert_eq!(
        s.options(),
        [OptionDesc::Card { card: orig }, OptionDesc::Decline],
        "any creature, or nothing"
    );
    assert!(
        s.find(P0, Zone::Battlefield, "Test Clone").is_none(),
        "not there yet"
    );
    choose_copy(&mut s, orig);
    let copy = s
        .find(P0, Zone::Battlefield, "Test Clone")
        .expect("the card entered");
    assert!(!s.st.object(copy).is_token);
    assert_eq!(looks(&s, copy), ("Test Healer".into(), Some(2), Some(2)));
    assert!(s.st.object(copy).counters.is_empty());
    s.pass_all();
    assert_eq!(life(&s, P0), 43, "the copy's enters trigger");
    assert_eq!(life(&s, P1), 40);
}

// CR 707.5: choosing nothing, it enters as itself — a 0/0 that dies (CR 704.5f).
#[test]
fn cr_707_5_clone_choosing_nothing_enters_as_itself() {
    let (clone, healer) = (test_clone(), healer());
    let mut sc = scenario(&[&clone, &healer]);
    sc.card(P0, Zone::Battlefield, "Plains");
    sc.card(P1, Zone::Battlefield, "Test Healer");
    sc.card(P0, Zone::Hand, "Test Clone");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Clone").pay().pass_all();
    s.pick("nothing", |_, o| *o == OptionDesc::Decline);
    assert!(
        s.find(P0, Zone::Graveyard, "Test Clone").is_some(),
        "a 0/0 dies"
    );
    assert_eq!(s.count(|e| matches!(e, Event::BecameCopy { .. })), 0);
}

// CR 707.5: the copied "enters with" ability applies (Skyshroud Behemoth example).
#[test]
fn cr_707_5_the_copied_enters_with_counters_applies() {
    let clone = test_clone();
    let big = creature(
        "Test Grower",
        "2 G",
        "Creature Beast",
        "1/1",
        "K:etbCounter:P1P1:2",
    );
    let mut sc = scenario(&[&clone, &big]);
    sc.card(P0, Zone::Battlefield, "Plains");
    let orig = sc.card(P1, Zone::Battlefield, "Test Grower");
    sc.card(P0, Zone::Hand, "Test Clone");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Clone").pay().pass_all();
    choose_copy(&mut s, orig);
    let copy = s.find(P0, Zone::Battlefield, "Test Clone").unwrap();
    assert_eq!(looks(&s, copy), ("Test Grower".into(), Some(3), Some(3)));
    assert_eq!(
        s.st.object(copy)
            .counters_of(card_model::CounterKind::PlusOne),
        2
    );
}

/// A land that may enter as a copy of a land (no "tapped").
fn mimic_land() -> String {
    "Name:Test Mimic Land\nManaCost:no cost\nTypes:Land\n\
     K:ETBReplacement:Copy:DBCopy:Optional\n\
     SVar:DBCopy:DB$ Clone | Choices$ Land.Other | SpellDescription$ You may have CARDNAME enter as a copy of any land on the battlefield.\n\
     Oracle:You may have Test Mimic Land enter as a copy of any land on the battlefield."
        .to_string()
}

fn shockland() -> String {
    "Name:Test Shockland\nManaCost:no cost\nTypes:Land Island Swamp\n\
     R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ DBTap | ReplacementResult$ Updated | Description$ Text.\n\
     SVar:DBTap:DB$ Tap | ETB$ True | Defined$ Self | UnlessCost$ PayLife<2> | UnlessPayer$ You\n\
     Oracle:As this land enters, you may pay 2 life. If you don't, it enters tapped."
        .to_string()
}

// CR 707.5, 614.12a: a land entering as a copy of a shock land is asked the copied "as
// this enters, you may pay 2 life" after it chose what to copy.
#[test]
fn cr_614_12a_copied_as_enters_choice_is_asked_after_the_copy_choice() {
    let (mimic, shock) = (mimic_land(), shockland());
    let mut sc = scenario(&[&mimic, &shock]);
    let orig = sc.card(P1, Zone::Battlefield, "Test Shockland");
    sc.card(P0, Zone::Hand, "Test Mimic Land");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pick(
        "play",
        |s, o| matches!(o, OptionDesc::PlayLand { card } if s.name(*card) == "Test Mimic Land"),
    );
    choose_copy(&mut s, orig);
    assert!(
        matches!(s.kind(), ChoiceKind::AsEnters { .. }),
        "then the copied choice"
    );
    assert_eq!(s.options(), [OptionDesc::Accept, OptionDesc::Decline]);
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    let land = s.find(P0, Zone::Battlefield, "Test Mimic Land").unwrap();
    assert_eq!(chars(&s.st, land).name, "Test Shockland");
    assert!(!s.st.object(land).tapped);
    assert_eq!(life(&s, P0), 38);
}

// CR 707.3, 707.9a (2026-11-06): a copy of a copy copies the copiable values the first copy
// has — the exception ("except it has haste") included.
#[test]
fn cr_707_3_a_copy_of_a_copy_has_the_exceptions() {
    let (goblin, healer, clone) = (mirror_goblin(), healer(), test_clone());
    let mut sc = scenario(&[&goblin, &healer, &clone]);
    sc.card(P0, Zone::Battlefield, "Plains");
    let gob = sc.card(P0, Zone::Battlefield, "Test Mirror Goblin");
    let orig = sc.card(P0, Zone::Battlefield, "Test Healer");
    sc.card(P0, Zone::Hand, "Test Clone");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    activate_on(&mut s, gob, orig);
    s.pass_all();
    s.pass_all();
    let token = *named(&s, "Test Healer")
        .iter()
        .find(|&&id| id != orig)
        .unwrap();
    s.cast("Test Clone").pay().pass_all();
    choose_copy(&mut s, token);
    let copy = s.find(P0, Zone::Battlefield, "Test Clone").unwrap();
    assert!(chars(&s.st, copy).has(card_model::Keyword::Haste));
    assert_eq!(looks(&s, copy), ("Test Healer".into(), Some(2), Some(2)));
}

fn warlord() -> String {
    creature(
        "Test Overlord",
        "1 R",
        "Legendary Creature Human Warrior",
        "3/3",
        "",
    )
}

// CR 903.3 (2026-11-06): the commander designation is no copiable value — a copy of a
// commander is no commander. CR 707.2b: the copy stays what it is when the original leaves.
#[test]
fn cr_707_2b_a_copy_of_a_commander_is_no_commander_and_outlives_it() {
    let (clone, lord) = (test_clone(), warlord());
    let mut sc = scenario(&[&clone, &lord]);
    sc.card(P0, Zone::Battlefield, "Plains");
    let cmd = sc.commander(P1, Zone::Battlefield, "Test Overlord");
    sc.card(P0, Zone::Hand, "Test Clone");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Clone").pay().pass_all();
    choose_copy(&mut s, cmd);
    let copy = s.find(P0, Zone::Battlefield, "Test Clone").unwrap();
    assert!(s.st.is_commander(cmd));
    assert!(!s.st.is_commander(copy));
    let view = engine_core::player_view(&s.st, P0);
    let ov = view.battlefield.iter().find(|o| o.id == copy).unwrap();
    assert!(!ov.is_commander);
    assert_eq!(ov.name, "Test Overlord");
    // The original leaves; the copy doesn't change.
    engine_core::actions::move_object(
        &mut s.st,
        cmd,
        Zone::Exile,
        engine_core::zones::LibraryPosition::Top,
        None,
    );
    assert_eq!(looks(&s, copy), ("Test Overlord".into(), Some(3), Some(3)));
}

// CR 704.5j (2026-11-06): a copy of a legendary permanent has its name and supertype — the
// legend rule applies to its controller's two. CR 707.9b: "except it isn't legendary"
// (Forge's `NonLegendary$`) — it doesn't.
#[test]
fn cr_704_5j_legend_rule_and_except_it_isnt_legendary() {
    let (lord, clone) = (warlord(), test_clone());
    let nonlegend = creature(
        "Test Imposter",
        "W",
        "Creature Shapeshifter",
        "0/0",
        "K:ETBReplacement:Copy:DBCopy:Optional\n\
         SVar:DBCopy:DB$ Clone | Choices$ Creature.Other | NonLegendary$ True | SpellDescription$ Text.\n\
         Oracle:You may have Test Imposter enter as a copy of any creature on the battlefield, except it isn't legendary.",
    );
    let mut sc = scenario(&[&lord, &clone, &nonlegend]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    let orig = sc.card(P0, Zone::Battlefield, "Test Overlord");
    sc.cards(P0, Zone::Hand, &["Test Imposter", "Test Clone"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Imposter").pay().pass_all();
    choose_copy(&mut s, orig);
    let imp = s.find(P0, Zone::Battlefield, "Test Imposter").unwrap();
    assert_eq!(chars(&s.st, imp).name, "Test Overlord");
    assert!(chars(&s.st, imp).supertypes.is_empty());
    assert_eq!(named(&s, "Test Overlord").len(), 2, "no legend rule");
    s.cast("Test Clone").pay().pass_all();
    choose_copy(&mut s, orig);
    assert_eq!(s.kind(), ChoiceKind::LegendRule, "two legendary Warlords");
}

// ---------------------------------------------------------------------------------------
// Token copies and token replacement effects (D-073).

fn season() -> String {
    "Name:Test Season\nManaCost:2\nTypes:Enchantment\n\
     R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | EffectOnly$ True | ReplaceWith$ Repl | Description$ Text.\n\
     SVar:Repl:DB$ ReplaceToken | Type$ Amount\n\
     Oracle:Text."
        .to_string()
}

// CR 111.2, 614.1a, 707.2 (2026-11-06): a token copy is created like any token — "twice
// that many" doubles it — and each of them is the copy, with what the instruction says
// about it (its haste).
#[test]
fn cr_614_1a_a_token_copy_is_doubled_and_each_is_a_copy() {
    let (goblin, healer, season) = (mirror_goblin(), healer(), season());
    let mut sc = scenario(&[&goblin, &healer, &season]);
    let gob = sc.card(P0, Zone::Battlefield, "Test Mirror Goblin");
    let orig = sc.card(P0, Zone::Battlefield, "Test Healer");
    sc.card(P0, Zone::Battlefield, "Test Season");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    activate_on(&mut s, gob, orig);
    s.pass_all();
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority
            && s.st.stack.is_empty()
            && s.st.turn.step == Step::PrecombatMain
    });
    let tokens: Vec<ObjectId> = named(&s, "Test Healer")
        .into_iter()
        .filter(|&id| id != orig)
        .collect();
    assert_eq!(tokens.len(), 2);
    for &t in &tokens {
        assert!(chars(&s.st, t).has(card_model::Keyword::Haste));
    }
    assert_eq!(life(&s, P0), 46, "two enters triggers");
}

// CR 707.5, 614.1c (2026-11-06): a token copy of a land that enters tapped enters tapped:
// the copied "enters" replacement effects apply as it is created.
#[test]
fn cr_707_5_a_token_copy_has_the_copied_enters_replacements() {
    let sketch = "Name:Test Sketching\nManaCost:W\nTypes:Sorcery\n\
        A:SP$ CopyPermanent | ValidTgts$ Land | TgtPrompt$ Select target land | SpellDescription$ Text.\n\
        Oracle:Create a token that's a copy of target land.";
    let tapland = "Name:Test Tapland\nManaCost:no cost\nTypes:Land\n\
        R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ ETBTapped | ReplacementResult$ Updated | Description$ Text.\n\
        SVar:ETBTapped:DB$ Tap | ETB$ True | Defined$ Self\nOracle:This land enters tapped.";
    let mut sc = scenario(&[sketch, tapland]);
    sc.card(P0, Zone::Battlefield, "Plains");
    let orig = sc.card(P1, Zone::Battlefield, "Test Tapland");
    sc.card(P0, Zone::Hand, "Test Sketching");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Sketching");
    s.target_object(orig).pay().pass_all();
    let token = *named(&s, "Test Tapland")
        .iter()
        .find(|&&id| id != orig)
        .unwrap();
    assert!(s.st.object(token).tapped);
    assert_eq!(s.st.object(token).controller, P0);
}

// CR 707.2, 611.2 (2026-11-06). Forge: `Defined$ Equipped | NonLegendary$ True |
// PumpKeywords$ Haste` — "create a token that's a copy of equipped creature, except it
// isn't legendary. That token gains haste." Not legendary is copiable; haste isn't: a copy
// of the token is not legendary and has no haste.
#[test]
fn equipped_creature_copied_nonlegendary_and_the_token_gains_haste() {
    let helm = "Name:Test Helm\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\n\
        A:AB$ CopyPermanent | Cost$ 1 | Defined$ Equipped | PumpKeywords$ Haste | NonLegendary$ True | SpellDescription$ Text.\n\
        Oracle:{1}: Create a token that's a copy of equipped creature, except it isn't legendary. That token gains haste.\\nEquip {1}";
    let (lord, clone) = (warlord(), test_clone());
    let mut sc = scenario(&[helm, &lord, &clone]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    let helm_id = sc.card(P0, Zone::Battlefield, "Test Helm");
    let orig = sc.card(P0, Zone::Battlefield, "Test Overlord");
    sc.attach(helm_id, orig);
    sc.card(P0, Zone::Hand, "Test Clone");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pick(
        "activate",
        |_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == helm_id),
    );
    s.pay().pass_all();
    let token = *named(&s, "Test Overlord")
        .iter()
        .find(|&&id| id != orig)
        .unwrap();
    let c = chars(&s.st, token);
    assert!(c.supertypes.is_empty() && c.has(card_model::Keyword::Haste));
    assert_eq!(named(&s, "Test Overlord").len(), 2, "no legend rule");
    s.cast("Test Clone").pay().pass_all();
    choose_copy(&mut s, token);
    let copy = s.find(P0, Zone::Battlefield, "Test Clone").unwrap();
    let c = chars(&s.st, copy);
    assert!(c.supertypes.is_empty(), "the exception is copied");
    assert!(
        !c.has(card_model::Keyword::Haste),
        "the gained haste is not"
    );
}

// Forge: `Defined$ Valid Permanent.token+YouCtrl` — "for each token you control, create a
// token that's a copy of that permanent".
#[test]
fn a_copy_of_each_token_you_control() {
    let harvest = "Name:Test Harvest\nManaCost:W\nTypes:Instant\n\
        A:SP$ CopyPermanent | Defined$ Valid Permanent.token+YouCtrl | SpellDescription$ Text.\n\
        Oracle:For each token you control, create a token that's a copy of that permanent.";
    let (goblin, healer) = (mirror_goblin(), healer());
    let mut sc = scenario(&[harvest, &goblin, &healer]);
    sc.card(P0, Zone::Battlefield, "Plains");
    let gob = sc.card(P0, Zone::Battlefield, "Test Mirror Goblin");
    let orig = sc.card(P0, Zone::Battlefield, "Test Healer");
    sc.card(P0, Zone::Hand, "Test Harvest");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    activate_on(&mut s, gob, orig);
    s.pass_all();
    s.pass_all();
    assert_eq!(named(&s, "Test Healer").len(), 2);
    s.cast("Test Harvest").pay().pass_all();
    s.pass_all();
    let healers = named(&s, "Test Healer");
    assert_eq!(
        healers.len(),
        3,
        "one more: a copy of the token, not of the card"
    );
    let newest = *healers.last().unwrap();
    assert!(
        chars(&s.st, newest).has(card_model::Keyword::Haste),
        "copied exception"
    );
}

// CR 707.4 (2026-11-06): a permanent that becomes a copy stays the same object: it doesn't
// enter or leave. Forge: `AB$ Clone | ValidTgts$ Land`.
#[test]
fn cr_707_4_a_permanent_becomes_a_copy_of_a_target() {
    let stage = "Name:Test Stage\nManaCost:no cost\nTypes:Land\n\
        A:AB$ Clone | Cost$ T | ValidTgts$ Land | TgtPrompt$ Select target land | SpellDescription$ Text.\n\
        Oracle:{T}: This land becomes a copy of target land.";
    let shock = shockland();
    let mut sc = scenario(&[stage, &shock]);
    let st_id = sc.card(P0, Zone::Battlefield, "Test Stage");
    let orig = sc.card(P1, Zone::Battlefield, "Test Shockland");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pick(
        "activate",
        |_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == st_id),
    );
    s.target_object(orig).pass_all();
    assert_eq!(chars(&s.st, st_id).name, "Test Shockland");
    assert!(s.st.objects.contains_key(&st_id), "the same object");
    assert_eq!(
        s.count(|e| matches!(e, Event::ZoneChange { old, .. } if *old == st_id)),
        0,
        "it didn't enter or leave"
    );
    assert_eq!(chars(&s.st, st_id).land_types.len(), 2);
}

// ---------------------------------------------------------------------------------------
// What isn't compiled.

#[test]
fn copy_forms_not_compiled_are_named() {
    // "… except it enters with an additional +1/+1 counter" (an effect on the side,
    // CR 707.9e).
    let spark = "Name:Test Spark\nManaCost:3 U\nTypes:Creature Illusion\nPT:0/0\n\
        K:ETBReplacement:Copy:DBCopy:Optional\n\
        SVar:DBCopy:DB$ Clone | Choices$ Creature.Other+YouCtrl | SubAbility$ DBPump | SpellDescription$ Text.\n\
        SVar:DBPump:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | ETB$ True\nOracle:Text.";
    assert!(forge_test_blockers(spark).contains(&"Clone:SubAbility".to_string()));
    // Two abilities blocked by the same name: both are explained (the second isn't
    // `unexplained:` because the name was already raised).
    let twice = "Name:Test Twice\nManaCost:R\nTypes:Creature Human\nPT:1/1\n\
        A:AB$ CopyPermanent | Cost$ T | ValidTgts$ Creature | AtEOT$ HandCombat | SpellDescription$ Text.\n\
        A:AB$ CopyPermanent | Cost$ 1 T | ValidTgts$ Creature | NumCopies$ 2 | AtEOT$ HandCombat | SpellDescription$ Text.\n\
        Oracle:Text.";
    assert_eq!(
        forge_test_blockers(twice),
        ["CopyPermanent:AtEOT HandCombat"]
    );
    // Ending when the target untaps is a different duration (D-372).
    let mirror = "Name:Test Mirror\nManaCost:2\nTypes:Artifact\n\
        A:AB$ Clone | Cost$ 2 | ValidTgts$ Artifact | Duration$ UntilTargetedUntaps | SpellDescription$ Text.\nOracle:Text.";
    assert!(forge_test_blockers(mirror).contains(&"param:Clone.Duration".to_string()));
    // A trigger that provides a card cannot instead identify a damage source.
    let works = "Name:Test Works\nManaCost:5\nTypes:Artifact\n\
        T:Mode$ ChangesZone | ValidCard$ Artifact.Other+YouCtrl | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ TrigCopy | TriggerDescription$ Text.\n\
        SVar:TrigCopy:DB$ CopyPermanent | Defined$ TriggeredSourceLKICopy\nOracle:Text.";
    assert!(
        forge_test_blockers(works)
            .contains(&"CopyPermanent:missing triggering permanent".to_string())
    );
    // A script that drops "except" from the card.
    let dropped = "Name:Test Dropped\nManaCost:W\nTypes:Sorcery\n\
        A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\n\
        Oracle:Create a token that's a copy of target creature, except it has flying.";
    assert!(forge_test_blockers(dropped).contains(&"oracle:says except".to_string()));
}

// ---------------------------------------------------------------------------------------
// Copies of a permanent with an "as this enters, choose …" ability (D-076).

const CHOOSE_CT: &str = "K:ETBReplacement:Other:ChooseCT\n\
    SVar:ChooseCT:DB$ ChooseType | Defined$ You | Type$ Creature | SpellDescription$ As CARDNAME enters, choose a creature type.";

fn kin_banner() -> String {
    format!(
        "Name:Test Kin Banner\nManaCost:3\nTypes:Artifact\n{CHOOSE_CT}\n\
         S:Mode$ Continuous | Affected$ Creature.ChosenType+YouCtrl | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\n\
         Oracle:As this artifact enters, choose a creature type.\\nCreatures you control of the chosen type get +1/+1."
    )
}

fn pick_type(s: &mut Script, ty: &str) {
    assert!(
        matches!(s.kind(), ChoiceKind::Choose { .. }),
        "asked to choose: {:?}",
        s.kind()
    );
    let ty = ty.to_string();
    s.pick(
        &format!("choose {ty}"),
        move |_, o| matches!(o, OptionDesc::CreatureType { name } if name.name() == ty),
    );
}

fn chosen_type(s: &Script, id: ObjectId) -> Option<&'static str> {
    s.st.object(id).chosen.iter().find_map(|c| match c {
        card_model::Chosen::CreatureType(t) => Some(t.name()),
        card_model::Chosen::Color(_)
        | card_model::Chosen::CardType(_)
        | card_model::Chosen::NontraditionalType(_)
        | card_model::Chosen::Number(_)
        | card_model::Chosen::BasicLand(_)
        | card_model::Chosen::Player(_)
        | card_model::Chosen::TwoPlayers(_)
        | card_model::Chosen::CardName { .. }
        | card_model::Chosen::KeywordPair(_)
        | card_model::Chosen::Word(_) => None,
    })
}

// CR 707.6 (2026-11-06): "any choices that have been made for that permanent aren't
// copied. Instead, if an object enters the battlefield as a copy of another permanent, the
// object's controller will get to make any 'as [this] enters the battlefield' choices for
// it." The copy choice comes first (CR 614.12a), then the copied one.
#[test]
fn cr_707_6_a_copy_makes_its_own_as_enters_choice() {
    let banner = kin_banner();
    let mimic = "Name:Test Mimic Artifact\nManaCost:1\nTypes:Artifact\n\
        K:ETBReplacement:Copy:DBCopy:Optional\n\
        SVar:DBCopy:DB$ Clone | Choices$ Artifact.Other | SpellDescription$ Text.\n\
        Oracle:You may have this artifact enter as a copy of any artifact on the battlefield.";
    let sketch = "Name:Test Sketching\nManaCost:W\nTypes:Sorcery\n\
        A:SP$ CopyPermanent | ValidTgts$ Artifact | TgtPrompt$ Select target artifact | SpellDescription$ Text.\n\
        Oracle:Create a token that's a copy of target artifact.";
    let mut sc = scenario(&[&banner, mimic, sketch]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains", "Plains"]);
    sc.card(P1, Zone::Battlefield, "Plains");
    let orig = sc.card(P1, Zone::Battlefield, "Test Kin Banner");
    sc.cards(P0, Zone::Hand, &["Test Mimic Artifact", "Test Sketching"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Mimic Artifact").pay().pass_all();
    choose_copy(&mut s, orig);
    assert_eq!(s.who(), P0);
    pick_type(&mut s, "Goblin");
    let copy = s
        .find(P0, Zone::Battlefield, "Test Mimic Artifact")
        .unwrap();
    assert_eq!(chars(&s.st, copy).name, "Test Kin Banner");
    assert_eq!(chosen_type(&s, copy), Some("Goblin"));
    // A token copy is asked too (CR 707.5, 614.12).
    s.cast("Test Sketching");
    s.target_object(orig).pay().pass_all();
    pick_type(&mut s, "Elf");
    let token = *named(&s, "Test Kin Banner")
        .iter()
        .find(|&&id| id != orig && id != copy)
        .unwrap();
    assert!(s.st.object(token).is_token);
    assert_eq!(chosen_type(&s, token), Some("Elf"));
}

// ---------------------------------------------------------------------------------------
// Views, save/load.

// CR 707.2: what a copy is, is public: the view shows the copied card (its picture and
// text) and the card the object is itself.
#[test]
fn the_view_shows_a_copy_as_what_it_copies() {
    let (clone, healer) = (test_clone(), healer());
    let mut sc = scenario(&[&clone, &healer]);
    sc.card(P0, Zone::Battlefield, "Plains");
    let orig = sc.card(P1, Zone::Battlefield, "Test Healer");
    sc.card(P0, Zone::Hand, "Test Clone");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Clone").pay().pass_all();
    choose_copy(&mut s, orig);
    let copy = s.find(P0, Zone::Battlefield, "Test Clone").unwrap();
    for viewer in [P0, P1] {
        let v = engine_core::player_view(&s.st, viewer);
        let ov = v.battlefield.iter().find(|o| o.id == copy).unwrap();
        assert_eq!(
            ov.card,
            s.st.object(orig).card,
            "the picture of the original"
        );
        assert_eq!(ov.printed, Some(s.st.object(copy).card), "and what it is");
        let plain = v.battlefield.iter().find(|o| o.id == orig).unwrap();
        assert_eq!(plain.printed, None);
    }
}

// Determinism (CLAUDE.md definition of done): a game with a copy on the battlefield and a
// token copy saved and loaded — or cloned — mid-game goes on exactly as the original.
#[test]
fn save_load_and_clone_with_copies_replay_identically() {
    let (goblin, healer, clone) = (mirror_goblin(), healer(), test_clone());
    let mut sc = scenario(&[&goblin, &healer, &clone]);
    sc.card(P0, Zone::Battlefield, "Plains");
    let gob = sc.card(P0, Zone::Battlefield, "Test Mirror Goblin");
    let orig = sc.card(P0, Zone::Battlefield, "Test Healer");
    sc.card(P0, Zone::Hand, "Test Clone");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    activate_on(&mut s, gob, orig);
    s.pass_all();
    s.pass_all();
    s.cast("Test Clone").pay().pass_all();
    // Suspended on the copy choice, with a token copy on the battlefield.
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    let saved = harness::save_json(&s.st);
    let mut loaded = harness::load_json(&saved).unwrap();
    let mut cloned = s.st.clone();
    assert_eq!(loaded.state_hash(), s.st.state_hash());
    let mut answers = Vec::new();
    for _ in 0..200 {
        let Some(d) = s.next.clone() else { break };
        let r = match &d.prim {
            Primitive::PickN { min, .. } => {
                Response::Pick((0..(*min).max(1).min(d.options.len())).collect())
            }
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..d.options.len()).collect()),
        };
        answers.push(r.clone());
        s.respond(r);
    }
    for st in [&mut loaded, &mut cloned] {
        harness::feed(st, &answers).unwrap();
        assert_eq!(st.state_hash(), s.st.state_hash());
        assert_eq!(st.log_hash, s.st.log_hash);
    }
}

// ---------------------------------------------------------------------------------------
// Double-faced permanents (CR 707.8, 707.8a) and regeneration (D-079).

const LARVA: &str = "Name:Test Larva\n\
    ManaCost:G\n\
    Types:Creature Insect\n\
    PT:2/2\n\
    A:AB$ SetState | Cost$ W | Defined$ Self | Mode$ Transform | SpellDescription$ Transform CARDNAME.\n\
    AlternateMode:DoubleFaced\n\
    Oracle:{W}: Transform Test Larva.\n\
    \n\
    ALTERNATE\n\
    \n\
    Name:Test Imago\n\
    ManaCost:no cost\n\
    Colors:white\n\
    Types:Creature Insect\n\
    PT:4/4\n\
    K:Flying\n\
    Oracle:Flying";

const SKETCH: &str = "Name:Test Sketching\nManaCost:W\nTypes:Sorcery\n\
    A:SP$ CopyPermanent | ValidTgts$ Creature | TgtPrompt$ Select target creature | SpellDescription$ Text.\n\
    Oracle:Create a token that's a copy of target creature.";

// CR 707.8a (2026-11-06): "If an effect creates a token that is a copy of a double-faced
// permanent …, the resulting token is a double-faced token that has both a front face and
// a back face. … If the token is a copy of a double-faced permanent with its back face up,
// the token enters the battlefield with its back face up." CR 712.7: a double-faced token
// can transform. CR 707.8: a Clone isn't double-faced — it copies the face that is up.
#[test]
fn cr_707_8a_a_token_copy_of_a_double_faced_permanent_has_both_faces() {
    let clone = test_clone();
    let mut sc = scenario(&[LARVA, SKETCH, &clone]);
    sc.cards(P0, Zone::Battlefield, &["Plains"; 4]);
    let orig = sc.card(P0, Zone::Battlefield, "Test Larva");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Sketching", "Test Sketching", "Test Clone"],
    );
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Sketching");
    s.target_object(orig).pay().pass_all();
    let token = *named(&s, "Test Larva")
        .iter()
        .find(|&&id| id != orig)
        .unwrap();
    assert_eq!(looks(&s, token), ("Test Larva".into(), Some(2), Some(2)));
    // It transforms, and then is its back face.
    s.pick(
        "transform the token",
        |_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == token),
    );
    s.pay().pass_all();
    assert_eq!(looks(&s, token), ("Test Imago".into(), Some(4), Some(4)));
    assert!(chars(&s.st, token).has(card_model::Keyword::Flying));
    let v = engine_core::player_view(&s.st, P0);
    let ov = v.battlefield.iter().find(|o| o.id == token).unwrap();
    assert_eq!(
        (ov.card, ov.face),
        (s.st.object(orig).card, 1),
        "both faces shown"
    );
    // A copy of it with its back face up enters with its back face up.
    s.cast("Test Sketching");
    s.target_object(token).pay().pass_all();
    let second = *named(&s, "Test Imago")
        .iter()
        .find(|&&id| id != token)
        .unwrap();
    assert_eq!(s.st.object(second).face, 1);
    assert_eq!(looks(&s, second), ("Test Imago".into(), Some(4), Some(4)));
    // A Clone copying the back face is that face only: not double-faced (CR 707.8).
    s.cast("Test Clone").pay().pass_all();
    choose_copy(&mut s, token);
    let c = s.find(P0, Zone::Battlefield, "Test Clone").unwrap();
    assert_eq!(chars(&s.st, c).name, "Test Imago");
    assert_eq!(
        chars(&s.st, c).mana_value(),
        0,
        "a copy of a back face: CR 202.3b"
    );
}

// D-079, CR 701.19a, 707.2 (2026-11-06): a copy has the copied "{W}: Regenerate this
// creature" — it regenerates itself; the shield is the object's (a status of the copy, not
// a copiable value): destroyed, the copy is tapped instead and stays.
#[test]
fn a_copy_regenerates_with_the_copied_ability() {
    let regen = creature(
        "Test Troll",
        "1 W",
        "Creature Troll",
        "2/2",
        "A:AB$ Regenerate | Cost$ W | SpellDescription$ Regenerate CARDNAME.\n\
         Oracle:{W}: Regenerate Test Troll.",
    );
    let smite = "Name:Test Smiting\nManaCost:W\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
    let clone = test_clone();
    let mut sc = scenario(&[&regen, smite, &clone]);
    sc.cards(P0, Zone::Battlefield, &["Plains"; 3]);
    let orig = sc.card(P1, Zone::Battlefield, "Test Troll");
    sc.cards(P0, Zone::Hand, &["Test Clone", "Test Smiting"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Clone").pay().pass_all();
    choose_copy(&mut s, orig);
    let copy = s.find(P0, Zone::Battlefield, "Test Clone").unwrap();
    s.pick(
        "regenerate the copy",
        |_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == copy),
    );
    s.pay().pass_all();
    s.cast("Test Smiting");
    s.target_object(copy).pay().pass_all();
    assert!(
        s.st.objects.contains_key(&copy),
        "regenerated, not destroyed"
    );
    assert!(s.st.object(copy).tapped);
    assert_eq!(
        s.count(|e| matches!(e, Event::Regenerated { object } if *object == copy)),
        1
    );
}

// ---------------------------------------------------------------------------------------
// Copies of Auras and Equipment (CR 303.4f–g, 301.5).

const BLESSING: &str = "Name:Test Blessing\nManaCost:W\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
    S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 2 | AddToughness$ 2 | Description$ Text.\n\
    Oracle:Enchant creature\\nEnchanted creature gets +2/+2.";

const MIRROR_ENCHANTMENT: &str = "Name:Test Mirror Enchantment\nManaCost:W\nTypes:Enchantment\n\
    K:ETBReplacement:Copy:DBCopy:Optional\n\
    SVar:DBCopy:DB$ Clone | Choices$ Enchantment.Other | SpellDescription$ Text.\n\
    Oracle:You may have this enchantment enter as a copy of any enchantment on the battlefield.";

// CR 303.4f (2026-11-06): an Aura entering the battlefield other than by resolving as an
// Aura spell — here a permanent entering as a copy of one, and a token copy of one — is
// attached to something its controller chooses as it enters (not targeted). CR 303.4g:
// with nothing it could enchant, it doesn't enter: a token isn't created.
#[test]
fn cr_303_4f_a_copy_of_an_aura_enchants_what_its_controller_chooses() {
    let sketch = "Name:Test Sketching\nManaCost:W\nTypes:Sorcery\n\
        A:SP$ CopyPermanent | ValidTgts$ Enchantment | TgtPrompt$ Select target enchantment | SpellDescription$ Text.\n\
        Oracle:Create a token that's a copy of target enchantment.";
    let healer = healer();
    let mut sc = scenario(&[BLESSING, MIRROR_ENCHANTMENT, sketch, &healer]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    let mine = sc.card(P0, Zone::Battlefield, "Test Healer");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Healer");
    let aura = sc.card(P0, Zone::Battlefield, "Test Blessing");
    sc.attach(aura, mine);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Mirror Enchantment", "Test Sketching"],
    );
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    assert_eq!(looks(&s, mine).1, Some(4));
    s.cast("Test Mirror Enchantment").pay().pass_all();
    choose_copy(&mut s, aura);
    assert_eq!(s.kind(), ChoiceKind::AuraHost);
    assert_eq!(s.who(), P0);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: mine },
            OptionDesc::Card { card: theirs }
        ]
    );
    s.pick("their Healer", |_, o| {
        *o == OptionDesc::Card { card: theirs }
    });
    let copy = s
        .find(P0, Zone::Battlefield, "Test Mirror Enchantment")
        .expect("it entered and stays");
    assert_eq!(s.st.object(copy).attached_to, Some(theirs));
    assert_eq!(looks(&s, theirs).1, Some(4));
    // A token copy of it, too.
    s.cast("Test Sketching");
    s.target_object(aura).pay();
    s.pass_all();
    s.pick("my Healer", |_, o| *o == OptionDesc::Card { card: mine });
    assert_eq!(looks(&s, mine).1, Some(6), "two Blessings");
    assert_eq!(named(&s, "Test Blessing").len(), 3);
}

// CR 303.4g: "If an Aura is entering the battlefield and there is no legal object or
// player for it to enchant, the Aura remains in its current zone, unless that zone is the
// stack. In that case, the Aura is put into its owner's graveyard instead of entering the
// battlefield. If the Aura is a token, it isn't created."
#[test]
fn cr_303_4g_a_copy_of_an_aura_with_nothing_to_enchant_doesnt_enter() {
    // "Enchant creature you control": P1's, on P1's creature; P0 controls no creature.
    let ward = "Name:Test Ownward\nManaCost:W\nTypes:Enchantment Aura\n\
        K:Enchant:Creature.YouCtrl:creature you control\n\
        Oracle:Enchant creature you control";
    let healer = healer();
    let mut sc = scenario(&[ward, MIRROR_ENCHANTMENT, &healer]);
    sc.cards(P0, Zone::Battlefield, &["Plains"]);
    let h = sc.card(P1, Zone::Battlefield, "Test Healer");
    let aura = sc.card(P1, Zone::Battlefield, "Test Ownward");
    sc.attach(aura, h);
    sc.card(P0, Zone::Hand, "Test Mirror Enchantment");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Enchantment").pay().pass_all();
    choose_copy(&mut s, aura);
    assert!(
        s.find(P0, Zone::Graveyard, "Test Mirror Enchantment")
            .is_some(),
        "from the stack to the graveyard"
    );
    assert!(
        s.find(P0, Zone::Battlefield, "Test Mirror Enchantment")
            .is_none()
    );
}

// CR 301.5 (2026-11-06): an Equipment copy enters unattached; the original stays on its
// creature.
#[test]
fn cr_301_5_an_equipment_copy_enters_unattached() {
    let axe = "Name:Test Axe\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\n\
        S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 2 | Description$ Text.\n\
        Oracle:Equipped creature gets +2/+0.\\nEquip {1}";
    let steel = "Name:Test Steel\nManaCost:1\nTypes:Artifact\n\
        K:ETBReplacement:Copy:DBCopy:Optional\n\
        SVar:DBCopy:DB$ Clone | Choices$ Artifact.Other | SpellDescription$ Text.\n\
        Oracle:You may have this artifact enter as a copy of any artifact on the battlefield.";
    let healer = healer();
    let mut sc = scenario(&[axe, steel, &healer]);
    sc.cards(P0, Zone::Battlefield, &["Plains"]);
    let h = sc.card(P0, Zone::Battlefield, "Test Healer");
    let eq = sc.card(P0, Zone::Battlefield, "Test Axe");
    sc.attach(eq, h);
    sc.card(P0, Zone::Hand, "Test Steel");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Steel").pay().pass_all();
    choose_copy(&mut s, eq);
    let copy = s.find(P0, Zone::Battlefield, "Test Steel").unwrap();
    assert_eq!(chars(&s.st, copy).name, "Test Axe");
    assert_eq!(s.st.object(copy).attached_to, None);
    assert_eq!(s.st.object(eq).attached_to, Some(h));
    assert_eq!(looks(&s, h).1, Some(4));
}

// D-229. A trigger referring to the permanent that entered or died
// can still use its copiable values after that object has disappeared.
const BIRD: &str = "Name:Test Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/3\nK:Flash\nOracle:Text.";
const NEST: &str = "Name:Test Nest\nManaCost:0\nTypes:Enchantment\n\
    T:Mode$ ChangesZone | ValidCard$ Creature.!token | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
    SVar:Echo:DB$ CopyPermanent | Defined$ TriggeredCardLKICopy\nOracle:Text.";
const BOUNCE_BIRD: &str = "Name:Test Fly Home\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const BORROW: &str = "Name:Test Borrow\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Echo\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn use_the_controller_when_resolving_or_the_last_controller_if_the_permanent_left() {
    for (creator, moved, expected) in [
        ("You", false, P0),
        ("You", true, P0),
        ("TriggeredCardController", false, P1),
        ("TriggeredCardController", true, P1),
    ] {
        let nest = NEST.replace(
            "TriggeredCardLKICopy",
            &format!("TriggeredCardLKICopy | Controller$ {creator}"),
        );
        let mut sc = scenario(&[BIRD, &nest, BOUNCE_BIRD, BORROW]);
        sc.card(P0, Zone::Battlefield, "Test Nest");
        sc.cards(P0, Zone::Hand, &["Test Bird", "Test Fly Home"]);
        sc.card(P1, Zone::Hand, "Test Borrow");
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.cast("Test Bird").pass_all();
        let entered = named(&s, "Test Bird")[0];
        s.pass()
            .cast("Test Borrow")
            .target_object(entered)
            .pass_all();
        assert_eq!(chars(&s.st, entered).controller, P1);
        if moved {
            s.cast("Test Fly Home").target_object(entered).pass_all();
            assert!(!s.st.objects.contains_key(&entered));
        }
        let mut loaded = harness::load_json(&harness::save_json(&s.st)).unwrap();
        for _ in 0..2 {
            let pass = s
                .options()
                .iter()
                .position(|o| *o == OptionDesc::Pass)
                .unwrap();
            s.pass();
            engine_core::step(&mut loaded, Response::Pick(vec![pass])).unwrap();
        }
        assert_eq!(loaded.state_hash(), s.st.state_hash());
        let birds = named(&s, "Test Bird");
        assert_eq!(birds.len(), if moved { 1 } else { 2 });
        let copy = *birds.iter().find(|&&id| id != entered).unwrap();
        assert_eq!(s.st.object(copy).owner, expected);
        assert_eq!(chars(&s.st, copy).controller, expected);
        assert!(s.st.object(copy).is_token);
    }
}

#[test]
fn lethal_damage_counters_and_legendary_status_do_not_survive_this_copy_effect() {
    let kill = "Name:Test Lightning\nManaCost:0\nTypes:Instant\n\
        A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 9 | SpellDescription$ Text.\nOracle:Text.";
    for subject in ["Self", "TriggeredCardLKICopy"] {
        let phoenix = creature(
            "Test Ember",
            "R",
            "Legendary Creature Phoenix",
            "1/2",
            &format!(
                "T:Mode$ ChangesZone | ValidCard$ Card.Self+!token | Origin$ Battlefield | Destination$ Graveyard | Execute$ Echo | TriggerDescription$ Text.\n\
            SVar:Echo:DB$ CopyPermanent | Defined$ {subject} | NonLegendary$ True | SetPower$ 2 | SetToughness$ 2 | AddColors$ Black | AddTypes$ Artifact | NumCopies$ 2"
            ),
        );
        let mut sc = scenario(&[&phoenix, kill]);
        let old = sc.card(P0, Zone::Battlefield, "Test Ember");
        sc.counters(old, card_model::CounterKind::PlusOne, 3);
        sc.card(P0, Zone::Hand, "Test Lightning");
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.cast("Test Lightning")
            .target_object(old)
            .pass_all()
            .pass_all();
        assert!(!s.st.objects.contains_key(&old));
        let copies = named(&s, "Test Ember");
        assert_eq!(copies.len(), 2);
        for id in copies {
            let c = chars(&s.st, id);
            assert_eq!((c.power, c.toughness), (Some(2), Some(2)));
            assert!(c.colors.contains(&card_model::Color::Black));
            assert!(c.colors.contains(&card_model::Color::Red));
            assert!(c.is(card_model::CardType::Artifact));
            assert!(!c.supertypes.contains(&card_model::Supertype::Legendary));
            assert!(s.st.object(id).counters.is_empty());
        }
    }
}

#[test]
fn an_end_step_ability_is_itself_copiable_but_a_delayed_trigger_is_not() {
    for (key, remaining) in [("AtEOTTrig", 1), ("AtEOT", 2)] {
        let script = MIRROR.replace("Test Echo", "Test Vanish").replace(
            "ValidTgts$ Creature",
            &format!("ValidTgts$ Creature | {key}$ Sacrifice"),
        );
        let mut sc = scenario(&[BIRD, MIRROR, &script]);
        let old = sc.card(P0, Zone::Battlefield, "Test Bird");
        sc.cards(P0, Zone::Hand, &["Test Vanish", "Test Echo"]);
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.cast("Test Vanish").target_object(old).pass_all();
        let copied = named(&s, "Test Bird")[1];
        s.cast("Test Echo").target_object(copied).pass_all();
        assert_eq!(named(&s, "Test Bird").len(), 3);
        assert_eq!(s.st.delayed.len(), usize::from(key == "AtEOT"));
        drive_until(&mut s, |s| s.st.turn.active == P1);
        assert_eq!(named(&s, "Test Bird").len(), remaining);
        assert!(!s.st.objects.contains_key(&copied));
    }
}

#[test]
fn the_permanent_copied_a_second_time_keeps_the_activated_exception() {
    let make = MIRROR
        .replace("Test Echo", "Test Chapel")
        .replace("ValidTgts$ Creature", "ValidTgts$ Creature | AddAbilities$ Pray")
        .replace(
            "Oracle:Text.",
            "SVar:Pray:AB$ GainLife | Cost$ Sac<1/CARDNAME> | Defined$ You | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.",
        );
    let mut sc = scenario(&[BIRD, MIRROR, &make]);
    let old = sc.card(P0, Zone::Battlefield, "Test Bird");
    sc.cards(P0, Zone::Hand, &["Test Chapel", "Test Echo"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Chapel").target_object(old).pass_all();
    let copied = named(&s, "Test Bird")[1];
    s.cast("Test Echo").target_object(copied).pass_all();
    let second = named(&s, "Test Bird")[2];
    let before = life(&s, P0);
    s.pick(
        "sacrifice the second copy",
        |_, o| matches!(o,OptionDesc::ActivateAbility {source,..} if *source==second),
    )
    .pass_all();
    assert_eq!(life(&s, P0), before + 3);
    assert_eq!(named(&s, "Test Bird"), [old, copied]);
}

#[test]
fn missing_trigger_context_and_unsupported_copy_exceptions_stay_blocked() {
    for bad in [
        MIRROR.replace("ValidTgts$ Creature", "Defined$ TriggeredCardLKICopy"),
        NEST.replace("TriggeredCardLKICopy", "TriggeredSourceLKICopy"),
        NEST.replace(
            "Origin$ Any | Destination$ Battlefield",
            "Origin$ Graveyard | Destination$ Exile",
        ),
        NEST.replace(
            "TriggeredCardLKICopy",
            "TriggeredCardLKICopy | TokenTapped$ False",
        ),
        NEST.replace(
            "TriggeredCardLKICopy",
            "TriggeredCardLKICopy | NonLegendary$ Maybe",
        ),
        NEST.replace("TriggeredCardLKICopy", "TriggeredAttackerLKICopy"),
        NEST.replace(
            "TriggeredCardLKICopy",
            "TriggeredCardLKICopy | Controller$ Opponent",
        ),
        NEST.replace(
            "TriggeredCardLKICopy",
            "TriggeredCardLKICopy | AddAbilities$ Missing",
        ),
        NEST.replace(
            "TriggeredCardLKICopy",
            "TriggeredCardLKICopy | AddColors$ Red | SetColor$ Green",
        ),
        NEST.replace(
            "TriggeredCardLKICopy",
            "TriggeredCardLKICopy | AtEOTTrig$ Unknown",
        ),
        MIRROR.replace(
            "ValidTgts$ Creature",
            "ValidTgts$ Creature | Controller$ TriggeredCardController",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn copy_a_token_that_ceased_to_exist_with_the_back_face_still_up() {
    let memorial = NEST.replace("Creature.!token", "Creature.token").replace(
        "Origin$ Any | Destination$ Battlefield",
        "Origin$ Battlefield | Destination$ Graveyard",
    );
    let kill = "Name:Test Remove\nManaCost:0\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[LARVA, MIRROR, kill, &memorial]);
    sc.cards(P0, Zone::Battlefield, &["Test Nest", "Plains"]);
    let source = sc.card(P0, Zone::Battlefield, "Test Larva");
    sc.cards(P0, Zone::Hand, &["Test Echo", "Test Remove"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Echo").target_object(source).pass_all();
    let first = named(&s, "Test Larva")[1];
    s.pick(
        "transform the token",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==first),
    )
    .pay()
    .pass_all();
    s.cast("Test Remove").target_object(first).pass_all();
    assert!(!s.st.objects.contains_key(&first));
    s.pass_all();
    let second = named(&s, "Test Imago")[0];
    assert_eq!(s.st.object(second).face, 1);
    assert!(s.st.object(second).copy.as_ref().is_some_and(|v| v.faces));
    assert!(chars(&s.st, second).has(card_model::Keyword::Flying));
}

#[test]
fn a_lone_delayed_exile_tracks_even_explicitly_recorded_tokens() {
    let nest = NEST.replace(
        "TriggeredCardLKICopy",
        "TriggeredCardLKICopy | PumpKeywords$ Haste | AtEOT$ Exile | RememberTokens$ True",
    );
    let mut sc = scenario(&[BIRD, &nest]);
    sc.card(P0, Zone::Battlefield, "Test Nest");
    sc.card(P0, Zone::Hand, "Test Bird");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Bird").pass_all().pass_all();
    let birds = named(&s, "Test Bird");
    assert_eq!(birds.len(), 2);
    assert_eq!(s.st.delayed[0].objects, [birds[1]]);
    assert!(chars(&s.st, birds[1]).has(card_model::Keyword::Haste));
    drive_until(&mut s, |s| s.st.turn.active == P1);
    assert_eq!(named(&s, "Test Bird"), [birds[0]]);
    for invalid in [
        nest.replace(" | AtEOT$ Exile", ""),
        format!("{nest}\nSVar:Else:Count$RememberedSize"),
        nest.replace(
            "RememberTokens$ True",
            "RememberTokens$ True | SubAbility$ More",
        ) + "\nSVar:More:DB$ Draw",
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}

#[test]
fn an_explicit_creature_death_clause_excludes_kindred_noncreatures() {
    let glass = "Name:Test Totem\nManaCost:0\nTypes:Kindred Artifact Bird\nOracle:";
    let erase = "Name:Test Erase\nManaCost:0\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
    for (word, expected) in [(" creature", 0), ("", 1)] {
        let phrase = format!(
            "Whenever another nontoken Bird{word} you control dies, create a token that's a copy of it."
        );
        let maker = format!(
            "Name:Test Shrine\nManaCost:0\nTypes:Enchantment\n\
            T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Bird.Other+!token+YouCtrl | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ {phrase}\n\
            SVar:Echo:DB$ CopyPermanent | Defined$ TriggeredCardLKICopy\nOracle:{phrase}"
        );
        let mut sc = scenario(&[glass, erase, &maker]);
        let bird = sc.card(P0, Zone::Battlefield, "Test Totem");
        sc.card(P0, Zone::Battlefield, "Test Shrine");
        sc.card(P0, Zone::Hand, "Test Erase");
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.cast("Test Erase").target_object(bird).pass_all();
        assert_eq!(s.st.stack.len(), expected);
        if !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert_eq!(named(&s, "Test Totem").len(), expected);
    }
}

#[test]
fn only_the_graveyard_card_can_pay_for_a_copy_of_the_old_permanent() {
    let shrine = "Name:Test Roost\nManaCost:0\nTypes:Enchantment\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.Other+!token+YouCtrl | TriggerZones$ Battlefield | Execute$ SetAside | OptionalDecider$ You | TriggerDescription$ Whenever another nontoken creature you control dies, you may exile it. If you do, create a token that's a copy of it.\n\
        SVar:SetAside:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | Defined$ TriggeredNewCardLKICopy | RememberChanged$ True | SubAbility$ Echo\n\
        SVar:Echo:DB$ CopyPermanent | Defined$ TriggeredCardLKICopy | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ End\n\
        SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
    let remove = "Name:Test Erase\nManaCost:0\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let exile = "Name:Test Purge\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
    for gone in [false, true] {
        let mut sc = scenario(&[BIRD, remove, exile, shrine]);
        let old = sc.card(P0, Zone::Battlefield, "Test Bird");
        sc.card(P0, Zone::Battlefield, "Test Roost");
        sc.cards(P0, Zone::Hand, &["Test Erase", "Test Purge"]);
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.cast("Test Erase").target_object(old).pass_all();
        if gone {
            let grave = s.find(P0, Zone::Graveyard, "Test Bird").unwrap();
            s.cast("Test Purge").target_object(grave).pass_all();
        }
        s.pass_all();
        if s.kind() == ChoiceKind::MayAbility {
            s.pick("exile", |_, o| *o == OptionDesc::Accept);
        }
        assert!(s.find(P0, Zone::Exile, "Test Bird").is_some());
        assert_eq!(named(&s, "Test Bird").len(), usize::from(!gone));
    }
}

// D-640. CR 614.12, 616.1c and 707.2. The entry replacement
// grants a type even at zero power. A type change is not a copy effect.
const TEACHER: &str = "Name:Test Coral Teacher\nManaCost:2\nTypes:Creature Fish Wizard\nPT:2/4\n\
    K:ETBReplacement:Other:Teach:Mandatory:Battlefield:Creature.YouCtrl+Other\n\
    SVar:Teach:DB$ PutCounter | ETB$ True | Defined$ ReplacedCard | CounterType$ P1P1 | CounterNum$ N | SubAbility$ Mark | SpellDescription$ Text.\n\
    SVar:Mark:DB$ Animate | Types$ Mutant | Duration$ Permanent | Defined$ ReplacedCard\n\
    SVar:N:Count$CardPower\nOracle:Text.";
const TINY: &str = "Name:Test Coral Larva\nManaCost:0\nTypes:Creature Insect\nPT:1/1\nOracle:Text.";
const WASH: &str = "Name:Test Ebb Tide\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn type_and_extra_counters_survive_the_source_but_a_later_copy_starts_fresh() {
    let clone = test_clone();
    let mut sc = scenario(&[TEACHER, TINY, WASH, &clone]);
    let teacher = sc.card(P0, Zone::Battlefield, "Test Coral Teacher");
    sc.counters(teacher, card_model::CounterKind::PlusOne, 1);
    sc.card(P0, Zone::Battlefield, "Plains");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Coral Larva", "Test Ebb Tide", "Test Clone"],
    );
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(teacher)).join(" ");
    assert!(
        text.contains("as a Mutant in addition to its other types"),
        "{text}"
    );
    s.cast("Test Coral Larva").pass_all();
    let student = named(&s, "Test Coral Larva")[0];
    s.cast("Test Ebb Tide").target_object(teacher).pass_all();
    let current = chars(&s.st, student);
    assert!(current.has_subtype("Insect") && current.has_subtype("Mutant"));
    assert_eq!(current.power, Some(4));
    s.cast("Test Clone").pay().pass_all();
    choose_copy(&mut s, student);
    let id = s.find(P0, Zone::Battlefield, "Test Clone").unwrap();
    let copied = chars(&s.st, id);
    assert!(copied.has_subtype("Insect") && !copied.has_subtype("Mutant"));
    assert_eq!(copied.power, Some(1));
}

#[test]
fn token_enters_with_the_type_even_if_the_source_has_no_power() {
    for n in [0, 2] {
        let teacher = TEACHER.replace("PT:2/4", &format!("PT:{n}/4"));
        let mut sc = scenario(&[&teacher, TINY, &mirror_goblin()]);
        let maker = sc.card(P0, Zone::Battlefield, "Test Mirror Goblin");
        let larva = sc.card(P0, Zone::Battlefield, "Test Coral Larva");
        sc.card(P0, Zone::Battlefield, "Test Coral Teacher");
        let mut s = Script::new(sc.build());
        activate_on(&mut s, maker, larva);
        s.pass_all();
        let id = named(&s, "Test Coral Larva")
            .into_iter()
            .find(|&o| o != larva)
            .unwrap();
        let token = chars(&s.st, id);
        assert!(token.has_subtype("Mutant") && token.has_subtype("Insect"));
        assert_eq!(
            s.st.object(id)
                .counters_of(card_model::CounterKind::PlusOne),
            n
        );
        assert!(!chars(&s.st, larva).has_subtype("Mutant"));
    }
}

#[test]
fn reject_unrelated_type_changes_when_creatures_enter() {
    for card in [
        TEACHER.replace("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        TEACHER.replace("Types$ Mutant", "Types$ Forest"),
        TEACHER.replace("Count$CardPower", "Count$CardToughness"),
        TEACHER.replace("Defined$ ReplacedCard", "Defined$ Self"),
        TEACHER.replace("Types$ Mutant", "Types$ Mutant | SetPower$ 3"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

// D-2242. The link belongs to the tokens made by this instruction.
// Their departure ability is copiable even though the link isn't.
const KEEPER: &str = "Name:Test Wake Keeper
ManaCost:0
Types:Creature Spirit
PT:2/2
S:Mode$ Continuous | Affected$ Spirit.YouCtrl | AddPower$ 1 | AddToughness$ 1 | AddKeyword$ Trample & Haste
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.Other+!token+YouCtrl | Execute$ First
SVar:First:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Exile | RememberChanged$ True | SubAbility$ Create
SVar:Create:DB$ CopyPermanent | Defined$ TriggeredCardLKICopy | AddTypes$ Spirit | AddTriggers$ Leave | AddSVars$ Restore | TokenRemembered$ Remembered | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ End
SVar:Leave:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Execute$ Restore
SVar:Restore:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Graveyard
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const PURGE: &str = "Name:Test Wake Purge\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card\nOracle:Text.";
const CHANGE: &str = "Name:Test Wake Beast\nManaCost:3\nTypes:Creature Beast\nPT:4/2\nK:Mutate:1\nK:Reach\nOracle:Text.";

const WAKE_PULL: &str = "Name:Test Wake Pull\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Graveyard\nOracle:Text.";
const SHIFTER: &str = "Name:Test Wake Shifter\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/3\nA:AB$ Clone | Cost$ T | ValidTgts$ Creature\nOracle:Text.";

fn wake_scene() -> Scenario {
    assert_eq!(forge_test_blockers(KEEPER), Vec::<String>::new());
    let mut sc = scenario(&[
        BIRD,
        BOUNCE_BIRD,
        BORROW,
        MIRROR,
        WASH,
        KEEPER,
        PURGE,
        CHANGE,
        WAKE_PULL,
        SHIFTER,
        &season(),
    ]);
    sc.turn(P0, Step::PrecombatMain);
    sc.card(P0, Zone::Battlefield, "Test Wake Keeper");
    sc.cards(P0, Zone::Hand, &["Test Ebb Tide"; 4]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Fly Home",
            "Test Borrow",
            "Test Echo",
            "Test Wake Purge",
        ],
    );
    sc
}

#[test]
fn a_doubled_death_copy_links_both_tokens_and_returns_the_owners_card_only_once() {
    for first in [0, 1] {
        let mut sc = wake_scene();
        let bird = sc.card(P1, Zone::Battlefield, "Test Bird");
        sc.card(P0, Zone::Battlefield, "Test Season");
        let mut s = Script::new(sc.build());
        s.cast("Test Borrow").target_object(bird).pass_all();
        s.cast("Test Ebb Tide")
            .target_object(bird)
            .pass_all()
            .pass_all();
        let tokens = named(&s, "Test Bird");
        assert_eq!(tokens.len(), 2);
        let exiled = s.find(P1, Zone::Exile, "Test Bird").unwrap();
        for &id in &tokens {
            let c = chars(&s.st, id);
            assert!(s.st.object(id).is_token);
            assert!(c.has_subtype("Bird") && c.has_subtype("Spirit"));
            assert!(c.has(card_model::Keyword::Haste) && c.has(card_model::Keyword::Trample));
            assert_eq!((c.power, c.toughness), (Some(2), Some(4)));
        }
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for game in [&mut s, &mut saved] {
            game.cast("Test Fly Home")
                .target_object(tokens[first])
                .pass_all();
            assert_eq!(game.st.stack.len(), 1);
            assert_eq!(game.st.stack[0].remembered, [exiled]);
            assert_eq!(game.find(P1, Zone::Exile, "Test Bird"), Some(exiled));
            game.pass_all();
            let returned = game.find(P1, Zone::Graveyard, "Test Bird").unwrap();
            game.cast("Test Ebb Tide")
                .target_object(tokens[1 - first])
                .pass_all();
            assert_eq!(game.st.stack.len(), 1);
            assert!(game.st.stack[0].remembered.is_empty());
            game.pass_all();
            assert_eq!(game.find(P1, Zone::Graveyard, "Test Bird"), Some(returned));
            assert!(game.find(P0, Zone::Graveyard, "Test Bird").is_none());
        }
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn later_copy_has_the_leave_trigger_but_no_access_to_the_exiled_card() {
    let mut sc = wake_scene();
    let bird = sc.card(P0, Zone::Battlefield, "Test Bird");
    let mut s = Script::new(sc.build());
    s.cast("Test Ebb Tide")
        .target_object(bird)
        .pass_all()
        .pass_all();
    let first = named(&s, "Test Bird")[0];
    let exiled = s.find(P0, Zone::Exile, "Test Bird").unwrap();
    s.cast("Test Echo").target_object(first).pass_all();
    let later = named(&s, "Test Bird")
        .into_iter()
        .find(|&id| id != first)
        .unwrap();
    s.cast("Test Ebb Tide").target_object(later).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack[0].remembered.is_empty());
    s.pass_all();
    assert_eq!(s.find(P0, Zone::Exile, "Test Bird"), Some(exiled));
    s.cast("Test Ebb Tide")
        .target("Test Wake Keeper")
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(chars(&s.st, first).power, Some(1));
    s.cast("Test Ebb Tide")
        .target_object(first)
        .pass_all()
        .pass_all();
    assert!(s.find(P0, Zone::Graveyard, "Test Bird").is_some());
}

#[test]
fn removing_the_graveyard_card_prevents_the_copy_even_if_it_reaches_exile() {
    let mut sc = wake_scene();
    let bird = sc.card(P0, Zone::Battlefield, "Test Bird");
    let mut s = Script::new(sc.build());
    s.cast("Test Ebb Tide").target_object(bird).pass_all();
    let grave = s.find(P0, Zone::Graveyard, "Test Bird").unwrap();
    s.cast("Test Wake Purge")
        .target_object(grave)
        .pass_all()
        .pass_all();
    assert!(s.find(P0, Zone::Exile, "Test Bird").is_some());
    assert!(named(&s, "Test Bird").is_empty());
}

#[test]
fn a_merged_death_creates_one_copy_and_links_every_exiled_component() {
    let mut sc = wake_scene();
    let bird = sc.card(P0, Zone::Battlefield, "Test Bird");
    sc.card(P0, Zone::Battlefield, "Forest");
    sc.card(P0, Zone::Hand, "Test Wake Beast");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Wake Beast")
        .target_object(bird)
        .pay()
        .pass_all();
    s.pick("below", |_, o| *o == OptionDesc::Mutate { above: false });
    s.cast("Test Ebb Tide").target_object(bird).pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::OrderMeld {
            object: bird,
            zone: Zone::Graveyard
        }
    );
    s.respond(Response::Order(vec![0, 1])).pass_all();
    let tokens = named(&s, "Test Bird");
    assert_eq!(tokens.len(), 1);
    let token = tokens[0];
    assert!(chars(&s.st, token).has(card_model::Keyword::Reach));
    for name in ["Test Bird", "Test Wake Beast"] {
        assert!(s.find(P0, Zone::Exile, name).is_some());
    }
    s.cast("Test Fly Home").target_object(token).pass_all();
    assert_eq!(s.st.stack[0].remembered.len(), 2);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
    s.respond(Response::Order(vec![1, 0]));
    for name in ["Test Bird", "Test Wake Beast"] {
        assert!(s.find(P0, Zone::Graveyard, name).is_some());
    }
}

#[test]
fn death_copy_rejects_unrelated_card_and_token_references() {
    for bad in [
        KEEPER.replace("Creature.Other+!token+YouCtrl", "Creature.YouCtrl"),
        KEEPER.replace("RememberChanged$ True", "RememberChanged$ False"),
        KEEPER.replace("TokenRemembered$ Remembered", "TokenRemembered$ Self"),
        KEEPER.replace("AddSVars$ Restore", "AddSVars$ End"),
        KEEPER.replace("ConditionPresent$ Card", "ConditionPresent$ Creature"),
        KEEPER.replace("ValidCard$ Card.Self", "ValidCard$ Creature"),
        KEEPER.replace(
            "Origin$ Exile | Destination$ Graveyard",
            "Origin$ Exile | Destination$ Hand",
        ),
        KEEPER.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn each_death_uses_its_own_exile_and_moving_that_card_breaks_the_link() {
    let mut sc = wake_scene();
    let birds = sc.cards(P0, Zone::Battlefield, &["Test Bird"; 2]);
    sc.card(P0, Zone::Hand, "Test Wake Pull");
    let mut s = Script::new(sc.build());
    let keeper = s.find(P0, Zone::Battlefield, "Test Wake Keeper").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(keeper)).join(" ");
    assert!(
        text.contains("exiled card")
            && text.contains("owner's graveyard")
            && text.contains("Spirit"),
        "{text}"
    );
    s.cast("Test Ebb Tide")
        .target_object(birds[0])
        .pass_all()
        .pass_all();
    let first = named(&s, "Test Bird")
        .into_iter()
        .find(|id| *id != birds[1])
        .unwrap();
    let first_card = s.st.zones.exile[0];
    s.cast("Test Ebb Tide")
        .target_object(birds[1])
        .pass_all()
        .pass_all();
    let other = named(&s, "Test Bird")
        .into_iter()
        .find(|id| *id != first)
        .unwrap();
    let other_card = s.st.zones.exile[1];
    s.cast("Test Ebb Tide").target_object(first).pass_all();
    assert_eq!(s.st.stack[0].remembered, [first_card]);
    s.cast("Test Wake Pull")
        .target_object(first_card)
        .pass_all();
    let grave = s.find(P0, Zone::Graveyard, "Test Bird").unwrap();
    s.cast("Test Wake Purge")
        .target_object(grave)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.find(P0, Zone::Graveyard, "Test Bird").is_none());
    s.cast("Test Ebb Tide").target_object(other).pass_all();
    assert_eq!(s.st.stack[0].remembered, [other_card]);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_ne!(s.st.zones.exile[0], first_card);
    assert_ne!(s.st.zones.exile[0], other_card);
}

#[test]
fn acquiring_the_same_departure_text_again_does_not_reuse_the_link() {
    let mut sc = wake_scene();
    let shifter = sc.card(P0, Zone::Battlefield, "Test Wake Shifter");
    let bird = sc.card(P0, Zone::Battlefield, "Test Bird");
    let mut s = Script::new(sc.build());
    s.cast("Test Ebb Tide")
        .target_object(shifter)
        .pass_all()
        .pass_all();
    let first = named(&s, "Test Wake Shifter")[0];
    s.cast("Test Ebb Tide")
        .target_object(bird)
        .pass_all()
        .pass_all();
    let other = named(&s, "Test Bird")[0];
    activate_on(&mut s, first, other);
    s.pass_all();
    assert_eq!(chars(&s.st, first).name, "Test Bird");
    s.cast("Test Ebb Tide").target_object(first).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack[0].remembered.is_empty());
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    s.cast("Test Ebb Tide")
        .target_object(other)
        .pass_all()
        .pass_all();
    assert!(s.find(P0, Zone::Graveyard, "Test Bird").is_some());
    assert!(s.find(P0, Zone::Exile, "Test Wake Shifter").is_some());
}
