//! The zone a triggered ability works from (D-111): a Forge trigger without `TriggerZones$`
//! works from every zone, and the compiler gives it the battlefield only where its event can
//! only happen there (CR 113.6) — this card entering (603.6a), combat and damage of this
//! permanent or of what it is attached to — and for permanent cards; everything else stays
//! blocked under the name of its kind. "When this enters, if you cast it" (CR 400.7d, 603.4)
//! and "when this land enters untapped" (603.10). Invented cards in Forge's format. Rules
//! text: docs/rules-notes/d111-trigger-zones.md.

use engine_core::events::{Event, StackExit};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

/// "When this creature enters, if you cast it, you gain 3 life."
fn ring_golem() -> String {
    card(
        "Test Ring Golem",
        "2",
        "Artifact Creature Golem",
        "PT:2/2\n\
         T:Mode$ ChangesZone | ValidCard$ Card.wasCastByYou+Self | Destination$ Battlefield | Execute$ TrigGain | TriggerDescription$ When CARDNAME enters, if you cast it, you gain 3 life.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 3",
        "When this creature enters, if you cast it, you gain 3 life.",
    )
}

/// "If you cast it from your hand, draw a card" and "if you didn't cast it from your hand,
/// you lose 2 life" — a legendary one, to be a commander.
fn hand_golem() -> String {
    card(
        "Test Hand Golem",
        "2",
        "Legendary Artifact Creature Golem",
        "PT:2/2\n\
         T:Mode$ ChangesZone | ValidCard$ Card.wasCastFromYourHandByYou+Self | Destination$ Battlefield | Execute$ TrigDraw | TriggerDescription$ When CARDNAME enters, if you cast it from your hand, draw a card.\n\
         SVar:TrigDraw:DB$ Draw | NumCards$ 1\n\
         T:Mode$ ChangesZone | ValidCard$ Card.!wasCastFromYourHandByYou+Self | Destination$ Battlefield | Execute$ TrigLose | TriggerDescription$ When CARDNAME enters, if you didn't cast it from your hand, you lose 2 life.\n\
         SVar:TrigLose:DB$ LoseLife | LifeAmount$ 2",
        "When this creature enters, if you cast it from your hand, draw a card.\\nWhen this creature enters, if you didn't cast it from your hand, you lose 2 life.",
    )
}

fn instant(name: &str, cost: &str, ability: &str, oracle: &str) -> String {
    card(
        name,
        cost,
        "Instant",
        &format!("A:SP$ {ability} | SpellDescription$ Text."),
        oracle,
    )
}

fn shift() -> String {
    card(
        "Test Shift",
        "W",
        "Instant",
        "A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | TgtPrompt$ Text | RememberTargets$ True | SubAbility$ DBReturn | SpellDescription$ Text.\n\
         SVar:DBReturn:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | GainControl$ True | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Exile target creature you control, then return that card to the battlefield under your control.",
    )
}

fn raise() -> String {
    card(
        "Test Raise",
        "B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | TgtPrompt$ Text | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.",
        "Return target creature card from your graveyard to the battlefield.",
    )
}

fn bounce() -> String {
    instant(
        "Test Bounce",
        "U",
        "ChangeZone | ValidTgts$ Creature | TgtPrompt$ Text | Origin$ Battlefield | Destination$ Hand",
        "Return target creature to its owner's hand.",
    )
}

/// "Copy target creature spell you control."
fn mirror() -> String {
    instant(
        "Test Mirror",
        "U",
        "CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell",
        "Copy target creature spell you control.",
    )
}

fn scenario(players: u8, cards: &[String], seed: u64) -> Scenario {
    let refs: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&refs, &[]),
        seed,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

/// Pass priority, and answer anything else with the least it allows, until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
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

/// Until P0 has priority again with the stack empty.
fn settle(s: &mut Script) {
    s.pass();
    drive_until(s, |s| {
        s.kind() == ChoiceKind::Priority && s.who() == P0 && s.st.stack.is_empty()
    });
}

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.player(p).life
}

fn find_on_battlefield(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == name)
        .collect()
}

fn text(cards: &[String], name: &str) -> String {
    let refs: Vec<&str> = cards.iter().map(String::as_str).collect();
    let cat = forge_test_catalog(&refs, &[]);
    card_model::describe::rules_text(cat.get(cat.find(name).expect(name))).join(" / ")
}

// CR 400.7d (2026-11-06): "An ability of a permanent can reference information about the
// spell that became that permanent as it resolved"; CR 601.2a: to cast a spell a player
// moves the card to the stack. CR 603.6a: the permanent that entered is checked for its
// enters-the-battlefield abilities, on the battlefield. Cast from the hand, it triggers;
// put onto the battlefield from a graveyard by an effect, it doesn't; exiled and returned
// (a new object, CR 400.7), it doesn't.
#[test]
fn cr_400_7d_if_you_cast_it_only_the_permanent_a_cast_spell_became() {
    let cards = [ring_golem(), shift(), raise()];
    let mut sc = scenario(2, &cards, 111);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Plains", "Plains", "Plains", "Swamp"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Ring Golem", "Test Shift", "Test Raise"],
    );
    sc.card(P0, Zone::Graveyard, "Test Ring Golem");
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Ring Golem").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 3, "cast: it triggers");
    // Exiled and returned: a new object that wasn't cast.
    let golem = find_on_battlefield(&s, "Test Ring Golem")[0];
    s.cast("Test Shift").target_object(golem).pay();
    settle(&mut s);
    assert_eq!(find_on_battlefield(&s, "Test Ring Golem").len(), 1);
    assert_eq!(life(&s, P0), before + 3, "blinked: it doesn't");
    // From the graveyard by an effect.
    let in_yard = s.find(P0, Zone::Graveyard, "Test Ring Golem").unwrap();
    s.cast("Test Raise").target_object(in_yard).pay();
    settle(&mut s);
    assert_eq!(find_on_battlefield(&s, "Test Ring Golem").len(), 2);
    assert_eq!(
        life(&s, P0),
        before + 3,
        "put onto the battlefield: it doesn't"
    );
    assert_eq!(
        text(&cards, "Test Ring Golem"),
        "When this creature enters, if you cast it, you gain 3 life."
    );
}

// CR 707.10: "a copy of a spell isn't cast"; CR 608.3f: a copy of a permanent spell becomes
// a token as it resolves. The original was cast and triggers; the token doesn't.
#[test]
fn cr_707_10_a_copy_of_the_spell_was_not_cast() {
    let cards = [ring_golem(), mirror()];
    let mut sc = scenario(2, &cards, 112);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Ring Golem", "Test Mirror"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Ring Golem").pay();
    s.cast("Test Mirror").target("Test Ring Golem").pay();
    settle(&mut s);
    let golems = find_on_battlefield(&s, "Test Ring Golem");
    assert_eq!(golems.len(), 2);
    assert_eq!(
        golems
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .count(),
        1
    );
    assert_eq!(life(&s, P0), before + 3, "only the cast one triggered");
}

// CR 603.4: an intervening "if" is checked as the ability triggers and again as it
// resolves; CR 400.7d: whether the permanent was cast is a fact about that object, which
// doesn't change — returned to its owner's hand in response, the ability still does what it
// says (its last known information says it was cast, CR 113.7a).
#[test]
fn cr_603_4_if_you_cast_it_still_holds_when_it_has_left() {
    let cards = [ring_golem(), bounce()];
    let mut sc = scenario(2, &cards, 113);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Ring Golem", "Test Bounce"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Ring Golem").pay();
    // The spell resolves; its ability goes on the stack.
    s.pass_all();
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.who() == P0 && !s.st.stack.is_empty()
    });
    assert_eq!(s.st.stack.len(), 1, "the ability is waiting");
    let golem = find_on_battlefield(&s, "Test Ring Golem")[0];
    s.cast("Test Bounce").target_object(golem).pay();
    settle(&mut s);
    assert!(s.find(P0, Zone::Hand, "Test Ring Golem").is_some());
    assert_eq!(life(&s, P0), before + 3, "it resolved all the same");
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::AbilityRemoved {
                reason: StackExit::ConditionFalse,
                ..
            }
        )),
        0,
        "nothing was removed for its condition"
    );
}

// CR 601.2a: the spell is cast from where the card was; "if you cast it from your hand" is
// false for a commander cast from the command zone (CR 903.8), and "if you didn't cast it
// from your hand" true — also for one put onto the battlefield without being cast. Cast
// from the hand, the other way round.
#[test]
fn cr_601_2a_cast_from_your_hand_or_not() {
    let cards = [hand_golem(), raise()];
    let mut sc = scenario(2, &cards, 114);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains", "Swamp"]);
    sc.commander(P0, Zone::Command, "Test Hand Golem");
    let mut s = Script::new(sc.build());
    let (life0, hand0) = (life(&s, P0), s.st.zones.hands[0].len());
    s.cast("Test Hand Golem").pay();
    settle(&mut s);
    assert_eq!(
        life(&s, P0),
        life0 - 2,
        "from the command zone: not from the hand"
    );
    assert_eq!(s.st.zones.hands[0].len(), hand0, "no card drawn");

    let mut sc = scenario(2, &cards, 115);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains", "Swamp"]);
    sc.cards(P0, Zone::Hand, &["Test Hand Golem", "Test Raise"]);
    let mut s = Script::new(sc.build());
    let (life0, hand0) = (life(&s, P0), s.st.zones.hands[0].len());
    s.cast("Test Hand Golem").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), life0);
    // (One card left the hand to be cast, one was drawn.)
    assert_eq!(s.st.zones.hands[0].len(), hand0, "cast from the hand: drew");

    let mut sc = scenario(2, &cards, 116);
    sc.cards(P0, Zone::Battlefield, &["Swamp"]);
    sc.cards(P0, Zone::Hand, &["Test Raise"]);
    sc.card(P0, Zone::Graveyard, "Test Hand Golem");
    let mut s = Script::new(sc.build());
    let life0 = life(&s, P0);
    let golem = s.find(P0, Zone::Graveyard, "Test Hand Golem").unwrap();
    s.cast("Test Raise").target_object(golem).pay();
    settle(&mut s);
    assert_eq!(
        life(&s, P0),
        life0 - 2,
        "not cast at all: not from the hand"
    );
    assert_eq!(
        text(&cards, "Test Hand Golem"),
        "When this creature enters, if you cast it from your hand, draw a card. / When this \
         creature enters, if you didn't cast it from your hand, you lose 2 life."
    );
}

/// "This land enters tapped unless you control three or more other Islands. When this land
/// enters untapped, you gain 2 life."
fn sanctuary() -> String {
    card(
        "Test Sanctuary",
        "no cost",
        "Land Island",
        "R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ LandTapped | ReplacementResult$ Updated | Description$ CARDNAME enters tapped unless you control three or more other Islands.\n\
         SVar:LandTapped:DB$ Tap | Defined$ Self | ETB$ True | ConditionPresent$ Island.YouCtrl+Other | ConditionCompare$ LT3\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+untapped | Execute$ TrigGain | TriggerDescription$ When CARDNAME enters untapped, you gain 2 life.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 2",
        "({T}: Add {U}.)\\nThis land enters tapped unless you control three or more other Islands.\\nWhen this land enters untapped, you gain 2 life.",
    )
}

// CR 110.5b: "Permanents enter the battlefield untapped … unless a spell or ability says
// otherwise"; CR 603.10: the objects as they are immediately after the event are checked.
// Entering untapped, it triggers — and tapping it for mana with the ability on the stack
// changes nothing (it is the event, not an intervening "if"); entering tapped, it doesn't.
#[test]
fn cr_603_10_when_this_land_enters_untapped() {
    let cards = [sanctuary()];
    let mut sc = scenario(2, &cards, 117);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Sanctuary", "Test Sanctuary"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.pick(
        "play the land",
        |s, o| matches!(o, OptionDesc::PlayLand { card } if s.name(*card) == "Test Sanctuary"),
    );
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.who() == P0
    });
    assert_eq!(
        s.st.stack.len(),
        1,
        "it entered untapped: the ability waits"
    );
    let land = find_on_battlefield(&s, "Test Sanctuary")[0];
    assert!(!s.st.object(land).tapped);
    s.pick(
        "tap it for mana",
        |_, o| matches!(o, OptionDesc::TapForMana { source, .. } if *source == land),
    );
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.who() == P0
    });
    assert!(s.st.object(land).tapped);
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 2, "judged as it entered");

    // With two Islands only, it enters tapped: no trigger.
    let mut sc = scenario(2, &cards, 118);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Sanctuary"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.pick(
        "play the land",
        |s, o| matches!(o, OptionDesc::PlayLand { card } if s.name(*card) == "Test Sanctuary"),
    );
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.who() == P0
    });
    assert!(s.st.stack.is_empty());
    assert!(
        s.st.object(find_on_battlefield(&s, "Test Sanctuary")[0])
            .tapped
    );
    assert_eq!(life(&s, P0), before);
    assert_eq!(
        text(&cards, "Test Sanctuary"),
        "{T}: Add {U}. / This land enters tapped unless you control three or more other \
         Islands. / When this land enters untapped, you gain 2 life."
    );
}

/// Attack `defender` with `attacker` alone.
fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    drive_until(s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    let mut attacked = false;
    while s.next.is_some() && s.kind() == ChoiceKind::DeclareAttackers {
        let i = s.options().iter().position(|o| {
            matches!(o, OptionDesc::Attack { attacker: a, defender: d } if *a == attacker && *d == defender)
        });
        attacked |= i.is_some();
        s.respond(Response::Pick(i.into_iter().collect()));
    }
    assert!(attacked, "it could attack");
}

// CR 113.6: abilities of a permanent function on the battlefield; CR 508.1a: only creatures
// attack; CR 301.5a: the creature an Equipment is attached to is the equipped creature.
// "Whenever equipped creature attacks" (Forge `Card.EquippedBy`, no `TriggerZones$`), and a
// creature's own "whenever this creature attacks" written `Creature.Self`, work from the
// battlefield: the equipped creature's attack triggers it, an unattached Equipment's doesn't.
#[test]
fn cr_113_6_whenever_equipped_creature_attacks() {
    let sword = card(
        "Test Animist Sword",
        "2",
        "Artifact Equipment",
        "K:Equip:2\n\
         T:Mode$ Attacks | ValidCard$ Card.EquippedBy | Execute$ TrigGain | TriggerDescription$ Whenever equipped creature attacks, you gain 2 life.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 2",
        "Whenever equipped creature attacks, you gain 2 life.\\nEquip {2}",
    );
    let lion = card(
        "Test Lion",
        "G",
        "Creature Cat",
        "PT:2/1\n\
         T:Mode$ Attacks | ValidCard$ Creature.Self | Execute$ TrigDraw | TriggerDescription$ Whenever CARDNAME attacks, draw a card.\n\
         SVar:TrigDraw:DB$ Draw | NumCards$ 1",
        "Whenever this creature attacks, draw a card.",
    );
    let bear = card("Test Bear", "G", "Creature Bear", "PT:2/2", "");
    let cards = [sword.clone(), lion.clone(), bear];
    let mut sc = scenario(2, &cards, 119);
    let s_id = sc.card(P0, Zone::Battlefield, "Test Animist Sword");
    let lion_id = sc.card(P0, Zone::Battlefield, "Test Lion");
    let bear_id = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.attach(s_id, bear_id);
    let mut s = Script::new(sc.build());
    let (life0, hand0) = (life(&s, P0), s.st.zones.hands[0].len());
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    // Both attack.
    while s.next.is_some() && s.kind() == ChoiceKind::DeclareAttackers {
        let i = s.options().iter().position(|o| {
            matches!(o, OptionDesc::Attack { attacker, defender } if (*attacker == bear_id || *attacker == lion_id) && *defender == P1)
        });
        s.respond(Response::Pick(i.into_iter().collect()));
    }
    drive_until(&mut s, |s| {
        s.st.turn.step == Step::DeclareBlockers || s.st.turn.step == Step::CombatDamage
    });
    assert_eq!(life(&s, P0), life0 + 2, "the equipped creature attacked");
    assert_eq!(s.st.zones.hands[0].len(), hand0 + 1, "the lion attacked");

    // Unattached, the Equipment sees nothing.
    let mut sc = scenario(2, &cards, 120);
    sc.card(P0, Zone::Battlefield, "Test Animist Sword");
    let bear_id = sc.card(P0, Zone::Battlefield, "Test Bear");
    let mut s = Script::new(sc.build());
    let life0 = life(&s, P0);
    attack(&mut s, bear_id, P1);
    drive_until(&mut s, |s| {
        s.st.turn.step == Step::DeclareBlockers || s.st.turn.step == Step::CombatDamage
    });
    assert_eq!(life(&s, P0), life0);
    assert_eq!(
        text(&cards, "Test Animist Sword"),
        "Whenever equipped creature attacks, you gain 2 life. / {2}: Attach this Equipment to \
         target creature you control. Activate only as a sorcery."
    );
    assert_eq!(
        text(&cards, "Test Lion"),
        "Whenever this creature attacks, draw a card."
    );
}

// CR 509.1a, 509.1h: "whenever equipped creature becomes blocked" — the attacking equipped
// creature, on the battlefield.
#[test]
fn cr_509_1h_whenever_equipped_creature_becomes_blocked() {
    let helm = card(
        "Test Blocked Helm",
        "R",
        "Artifact Equipment",
        "K:Equip:1\n\
         T:Mode$ AttackerBlocked | ValidCard$ Creature.EquippedBy | Execute$ TrigDraw | TriggerDescription$ Whenever equipped creature becomes blocked, draw a card.\n\
         SVar:TrigDraw:DB$ Draw | NumCards$ 1",
        "Whenever equipped creature becomes blocked, draw a card.\\nEquip {1}",
    );
    let bear = card("Test Bear", "G", "Creature Bear", "PT:2/2", "");
    let cards = [helm, bear];
    let mut sc = scenario(2, &cards, 121);
    let h = sc.card(P0, Zone::Battlefield, "Test Blocked Helm");
    let attacker = sc.card(P0, Zone::Battlefield, "Test Bear");
    let blocker = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.attach(h, attacker);
    let mut s = Script::new(sc.build());
    let hand0 = s.st.zones.hands[0].len();
    attack(&mut s, attacker, P1);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
    while s.next.is_some() && s.kind() == ChoiceKind::DeclareBlockers {
        let i = s
            .options()
            .iter()
            .position(|o| matches!(o, OptionDesc::Block { attacker: a, .. } if *a == attacker));
        s.respond(Response::Pick(i.into_iter().collect()));
    }
    let _ = blocker;
    drive_until(&mut s, |s| {
        s.st.turn.step == Step::CombatDamage || s.st.turn.step == Step::EndOfCombat
    });
    assert_eq!(s.st.zones.hands[0].len(), hand0 + 1, "it became blocked");
}

// The classes that stay blocked, each by the name of its kind (CR 113.6k: a trigger
// condition that can't trigger from the battlefield works where it can — the compiler
// doesn't decide those yet), and the shapes of "this card, if it also …" that aren't read.
#[test]
fn what_stays_blocked() {
    let t = |types: &str, line: &str| {
        card(
            "Test Unstated",
            "1",
            types,
            &format!(
                "PT:1/1\nT:{line} | Execute$ TrigGain | TriggerDescription$ Text.\nSVar:TrigGain:DB$ GainLife | LifeAmount$ 1"
            ),
            "Text.",
        )
    };
    let has = |c: &str, b: &str| {
        let got = forge_test_blockers(c);
        assert!(got.iter().any(|x| x == b), "{b} not in {got:?}");
    };
    // "When this card is put into a graveyard from anywhere" (113.6k).
    has(
        &t(
            "Creature Golem",
            "Mode$ ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Card.Self",
        ),
        "trig:zone unstated (this card moving between other zones)",
    );
    // D-341 supports "when you cast this spell" on the stack.
    // A copy put directly on the stack was not cast.
    assert!(
        forge_test_blockers(&t(
            "Creature Golem",
            "Mode$ SpellCast | ValidCard$ Card.Self"
        ))
        .is_empty()
    );
    has(
        &t(
            "Creature Golem",
            "Mode$ SpellCastOrCopy | ValidCard$ Card.Self",
        ),
        "trig:zone unstated (casting this spell)",
    );
    // An instant's own "whenever this deals damage" is about the spell.
    let bolt = "Name:Test Bolt\nManaCost:R\nTypes:Instant\n\
        A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\n\
        T:Mode$ DamageDone | ValidSource$ Card.Self | Execute$ TrigGain | TriggerDescription$ Text.\n\
        SVar:TrigGain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    has(bolt, "trig:zone unstated (an instant or sorcery)");
    // A step, without anything saying where.
    has(
        &t(
            "Creature Golem",
            "Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You",
        ),
        "trig:zone unstated (a step or turn)",
    );
    // D-1432. The unstated battlefield zone is supported for
    // this permanent alone. A mixed subject still needs a zone.
    assert!(
        forge_test_blockers(&t(
            "Creature Golem",
            "Mode$ Transformed | ValidCard$ Card.Self"
        ))
        .is_empty()
    );
    has(
        &t(
            "Creature Golem",
            "Mode$ Transformed | ValidCard$ Card.Self,Creature.Other",
        ),
        "trig:zone unstated (an event of this permanent)",
    );
    // "If it's attacking" changes while the ability waits (a real 603.4 recheck): not read.
    has(
        &t(
            "Creature Golem",
            "Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+attacking",
        ),
        "filter:.Self+",
    );
    // "This creature, if it is a creature" is a real qualification as it enters.
    has(
        &t(
            "Creature Golem",
            "Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Self+wasCast",
        ),
        "filter:.Self+",
    );
    // "Cast from their hand": not read.
    has(
        &t(
            "Creature Golem",
            "Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+wasCastFromTheirHand",
        ),
        "filter:.wasCastFromTheirHand",
    );
    // "If you cast it" with an intervening "if" of the script's own besides.
    has(
        &t(
            "Creature Golem",
            "Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+wasCastByYou | IsPresent$ Creature.YouCtrl+Other",
        ),
        "trig:if it was cast and another condition",
    );
    // "If you cast it" anywhere else (an effect's filter) is not read.
    let elsewhere = "Name:Test Elsewhere\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Destroy | Cost$ T | ValidTgts$ Creature.wasCastByYou | SpellDescription$ Text.\n\
        Oracle:Text.";
    has(elsewhere, "filter:.wasCastByYou");
}

// The Oracle guard (D-111): a trigger the compiler gave the battlefield must not be one whose
// printed trigger condition names another zone for the card — here a script says "when this
// enters", the card "when this is put into your graveyard from your library". The card's own
// name ("… of the Hand") is not read as a zone, and an intervening "if you cast it from your
// hand" comes after the condition.
#[test]
fn the_guard_reads_the_trigger_condition() {
    let wrong = card(
        "Test Wrong Zone",
        "1",
        "Creature Golem",
        "PT:1/1\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+wasCast | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
        "When this creature is put into your graveyard from your library, you gain 1 life.",
    );
    assert!(
        forge_test_blockers(&wrong)
            .iter()
            .any(|b| b == "oracle:a trigger names another zone")
    );
    let named = card(
        "Test Keeper of the Hand",
        "1",
        "Creature Golem",
        "PT:1/1\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.wasCastFromYourHandByYou+Self | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
        "When Test Keeper of the Hand enters, if you cast it from your hand, you gain 1 life.",
    );
    assert_eq!(forge_test_blockers(&named), Vec::<String>::new());
    let equip = card(
        "Test Graveyard Shovel",
        "1",
        "Artifact Equipment",
        "K:Equip:1\n\
         T:Mode$ Attacks | ValidCard$ Card.EquippedBy | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
        "Whenever equipped creature attacks or is put into a graveyard from your hand, you gain 1 life.\\nEquip {1}",
    );
    assert!(
        forge_test_blockers(&equip)
            .iter()
            .any(|b| b == "oracle:a trigger names another zone")
    );
}

// "Whenever equipped creature attacks, draw a card if you control three or more attacking
// creatures": the condition is on the draw (`ConditionPresent$` of the `DB$`), asked as the
// ability resolves — not an intervening "if" (CR 603.4) of the trigger.
#[test]
fn a_condition_of_the_effect_is_not_an_intervening_if() {
    let blade = card(
        "Test Beacon Blade",
        "1 W",
        "Artifact Equipment",
        "K:Equip:2\n\
         T:Mode$ Attacks | ValidCard$ Creature.EquippedBy | Execute$ TrigDraw | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw | Defined$ You | ConditionPresent$ Creature.attacking+YouCtrl | ConditionCompare$ GE3",
        "Whenever equipped creature attacks, draw a card if you control three or more attacking creatures.\\nEquip {2}",
    );
    let cat = forge_test_catalog(&[&blade], &[]);
    let def = cat.get(cat.find("Test Beacon Blade").unwrap());
    let trig = def
        .abilities
        .iter()
        .find_map(|a| match a {
            card_model::AbilityDef::Triggered {
                intervening_if,
                body,
                ..
            } => Some((intervening_if, body)),
            _ => None,
        })
        .unwrap();
    assert!(trig.0.is_none(), "{:?}", trig.0);
    assert!(
        matches!(&trig.1.modes()[0].effect, card_model::Effect::If { .. }),
        "{:?}",
        trig.1
    );
}

// CR 111.1, 608.3f: "when this enters, if it isn't a token" — the card entering triggers, a
// token copy of its spell doesn't. "If it was cast" (by anyone, CR 400.7d): cast, it
// triggers; put onto the battlefield from a graveyard, not.
#[test]
fn cr_111_1_if_it_isnt_a_token_and_if_it_was_cast() {
    let twin = card(
        "Test Nontoken Golem",
        "1",
        "Artifact Creature Golem",
        "PT:1/1\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+!token | Execute$ TrigGain | TriggerDescription$ When CARDNAME enters, if it isn't a token, you gain 1 life.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
        "When this creature enters, if it isn't a token, you gain 1 life.",
    );
    let any = card(
        "Test Cast Golem",
        "1",
        "Artifact Creature Golem",
        "PT:1/1\n\
         T:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Card.Self+wasCast | Execute$ TrigGain | TriggerDescription$ When CARDNAME enters, if it was cast, you gain 2 life.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 2",
        "When this creature enters, if it was cast, you gain 2 life.",
    );
    let cards = [twin, any, mirror(), raise()];
    let mut sc = scenario(2, &cards, 122);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Island", "Swamp", "Swamp"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Nontoken Golem",
            "Test Mirror",
            "Test Raise",
            "Test Cast Golem",
        ],
    );
    sc.card(P0, Zone::Graveyard, "Test Cast Golem");
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Nontoken Golem").pay();
    s.cast("Test Mirror").target("Test Nontoken Golem").pay();
    settle(&mut s);
    assert_eq!(find_on_battlefield(&s, "Test Nontoken Golem").len(), 2);
    assert_eq!(life(&s, P0), before + 1, "the card did, the token didn't");
    s.cast("Test Cast Golem").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 3, "cast");
    let in_yard = s.find(P0, Zone::Graveyard, "Test Cast Golem").unwrap();
    s.cast("Test Raise").target_object(in_yard).pay();
    settle(&mut s);
    assert_eq!(find_on_battlefield(&s, "Test Cast Golem").len(), 2);
    assert_eq!(life(&s, P0), before + 3, "not cast");
    assert_eq!(
        text(&cards, "Test Nontoken Golem"),
        "When this creature enters, if it isn't a token, you gain 1 life."
    );
    assert_eq!(
        text(&cards, "Test Cast Golem"),
        "When this creature enters, if it was cast, you gain 2 life."
    );
}

// CR 601.2a, 400.7d with D-110's mana: a spell paid with mana whose rider makes it impossible
// to counter was cast all the same — the permanent it becomes knows it.
#[test]
fn cr_400_7d_cast_with_rider_mana() {
    let grove = card(
        "Test Rider Grove",
        "no cost",
        "Land",
        "A:AB$ Mana | Cost$ T | Produced$ C | AddsNoCounter$ True | SpellDescription$ Add {C}. That spell can't be countered.",
        "{T}: Add {C}. If that mana is spent on a spell, that spell can't be countered.",
    );
    let cards = [ring_golem(), grove];
    let mut sc = scenario(2, &cards, 123);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Rider Grove", "Test Rider Grove"],
    );
    sc.card(P0, Zone::Hand, "Test Ring Golem");
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Ring Golem").pay();
    assert!(s.st.stack[0].uncounterable, "the rider applied");
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 3, "it was cast");
}

// CR 608.2g, 601.2a: a spell cast while an effect resolves ("you may cast a spell … from your
// hand without paying its mana cost", `Effect::PlayNow`) is cast — by the player the effect
// lets cast it, who becomes its controller — so "if you cast it" holds for that player.
#[test]
fn cr_608_2g_cast_while_an_effect_resolves() {
    let expertise = card(
        "Test Free Study",
        "1 U",
        "Sorcery",
        "A:SP$ Draw | NumCards$ 1 | SubAbility$ DBPlay | SpellDescription$ Text.\n\
         SVar:DBPlay:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True",
        "Draw a card. You may cast a spell with mana value 2 or less from your hand without paying its mana cost.",
    );
    let cards = [ring_golem(), expertise];
    let mut sc = scenario(2, &cards, 124);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Free Study", "Test Ring Golem"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    let golem = s.find(P0, Zone::Hand, "Test Ring Golem").unwrap();
    s.cast("Test Free Study").pay().pass_all();
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { .. }),
        "{:?}",
        s.kind()
    );
    s.pick("the golem", |_, o| *o == OptionDesc::Card { card: golem });
    settle(&mut s);
    let on = find_on_battlefield(&s, "Test Ring Golem");
    assert_eq!(on.len(), 1);
    assert_eq!(s.st.object(on[0]).controller, P0);
    assert_eq!(
        life(&s, P0),
        before + 3,
        "cast by P0 while the effect resolved"
    );
}
