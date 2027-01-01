//! D-112 part 4: zone-change triggers about zones other than the battlefield — "is put into a
//! graveyard from anywhere", "leaves your graveyard", "is put into exile from your library",
//! "is returned to your hand from the battlefield". Invented cards in Forge's script format,
//! compiled the way real ones are, then played.
//! Rules text: docs/rules-notes/d112-zone-change-triggers.md (part 4).

use engine_core::client::{EventView, Seat};
use engine_core::events::Event;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const TOKENS: [(&str, &str); 1] = [(
    "g_1_1_test_squirrel",
    "Name:Test Squirrel Token\nManaCost:no cost\nTypes:Creature Squirrel\nPT:1/1\nOracle:Text.",
)];

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    let oracle = if body.contains("T:Mode$ ChangesZoneAll") {
        "Whenever one or more things leave, do it."
    } else {
        "Text."
    };
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

fn sorcery(name: &str, body: &str) -> String {
    card(
        name,
        "W",
        "Sorcery",
        &format!("A:SP$ {body} | SpellDescription$ Text."),
    )
}

fn bear() -> String {
    card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2")
}

/// An enchantment: "Whenever <when>, you gain 1 life."
fn watcher(name: &str, when: &str) -> String {
    card(
        name,
        "W",
        "Enchantment",
        &format!(
            "T:Mode$ {when} | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
             SVar:TrigGain:DB$ GainLife | LifeAmount$ 1"
        ),
    )
}

/// "Whenever a creature card is put into your graveyard from anywhere, you gain 1 life."
fn gravewatch() -> String {
    watcher(
        "Test Gravewatch",
        "ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Creature.!token+YouOwn",
    )
}

/// "Whenever a creature card leaves your graveyard, you gain 1 life."
fn exodus() -> String {
    watcher(
        "Test Exodus",
        "ChangesZone | Origin$ Graveyard | Destination$ Any | ValidCard$ Creature.YouOwn",
    )
}

fn scenario(cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&all, &TOKENS),
        1124,
    );
    for p in [P0, P1] {
        sc.library(p, "Plains", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Plains"; 8]);
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..60 {
        while let Primitive::Allocate { total, per_max, .. } = s.decision().prim.clone() {
            let mut left = total;
            let mut v = vec![0; per_max.len()];
            for (i, m) in per_max.iter().enumerate() {
                v[i] = left.min(*m);
                left -= v[i];
            }
            s.respond(Response::Allocate(v));
        }
        if s.decision().kind != engine_core::ChoiceKind::Priority {
            let r = match s.decision().prim.clone() {
                Primitive::PickN { min, .. } => Response::Pick((0..min.max(1)).collect()),
                Primitive::PickNumber { min, .. } => Response::Number(min),
                Primitive::Allocate { per_min, .. } => Response::Allocate(per_min),
                Primitive::Order => Response::Order((0..s.options().len()).collect()),
            };
            s.respond(r);
            continue;
        }
        if s.st.stack.is_empty() {
            return;
        }
        s.pass_all();
    }
    panic!("the stack did not empty: {:?}", s.decision());
}

fn named(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| chars(&s.st, id).name == name)
        .collect()
}

fn triggered(s: &Script, name: &str) -> usize {
    s.events
        .iter()
        .filter(|e| {
            matches!(e, Event::Triggered { ability, .. }
            if s.st.catalog.get(ability.card).name == name)
        })
        .count()
}

fn graveyard(s: &Script, p: PlayerId, name: &str) -> Vec<ObjectId> {
    s.st.zones.graveyards[p.0 as usize]
        .iter()
        .copied()
        .filter(|&id| chars(&s.st, id).name == name)
        .collect()
}

// CR 603.6c, 603.10: "put into your graveyard from anywhere" is judged where the card went:
// a creature card discarded, milled, or dying (it is a creature card in the graveyard) — but
// not a token, which is no card (CR 111.1), nor a card that was a creature only on the
// battlefield.
#[test]
fn put_into_a_graveyard_from_anywhere_is_judged_in_the_graveyard() {
    let discard = sorcery(
        "Test Toss",
        "Discard | Defined$ You | NumCards$ 1 | Mode$ TgtChoose",
    );
    let mill = sorcery("Test Mill", "Mill | Defined$ You | NumCards$ 2");
    let wreck = sorcery("Test Wreck", "DestroyAll | ValidCards$ Creature,Artifact");
    let muster = sorcery("Test Muster", "Token | TokenScript$ g_1_1_test_squirrel");
    let animator = card(
        "Test Animator",
        "W",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Artifact.YouCtrl | AddType$ Creature | SetPower$ 2 | SetToughness$ 2 | Description$ Text.",
    );
    let relic = card("Test Relic", "1", "Artifact", "");
    let mut sc = scenario(&[
        gravewatch(),
        discard,
        mill,
        wreck,
        muster,
        animator,
        relic,
        bear(),
    ]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Gravewatch", "Test Animator", "Test Relic"],
    );
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Toss",
            "Test Grizzly",
            "Test Mill",
            "Test Muster",
            "Test Wreck",
        ],
    );
    // The top two cards of the library: two creature cards to mill.
    sc.cards(P0, Zone::Library, &["Test Grizzly", "Test Grizzly"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Toss").pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Gravewatch"), 1, "the Grizzly discarded");
    s.cast("Test Mill").pay();
    settle(&mut s);
    assert_eq!(
        triggered(&s, "Test Gravewatch"),
        3,
        "two creature cards milled"
    );
    s.cast("Test Muster").pay();
    settle(&mut s);
    assert_eq!(named(&s, "Test Squirrel Token").len(), 1);
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert!(named(&s, "Test Grizzly").is_empty() && named(&s, "Test Relic").is_empty());
    assert_eq!(
        triggered(&s, "Test Gravewatch"),
        4,
        "the Grizzly that died; not the token, not the Relic (no creature card there)"
    );
}

// CR 603.10, 603.6c: "from anywhere" doesn't look back — a permanent that leaves the
// battlefield with the creature doesn't see it arrive in the graveyard.
#[test]
fn from_anywhere_is_not_seen_by_what_left_with_it() {
    let keeper = card(
        "Test Keeper",
        "W",
        "Creature Spirit",
        "PT:1/1\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Creature.Other+YouOwn | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Whenever another creature card is put into your graveyard from anywhere, you gain 1 life.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
    );
    let wreck = sorcery("Test Wreck", "DestroyAll | ValidCards$ Creature");
    let mut sc = scenario(&[keeper, wreck, bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Keeper", "Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Wreck"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Keeper"), 0);
}

// CR 603.10a: "leaves your graveyard" looks back — for any zone it goes to: a hand, exile,
// the battlefield, and the stack when it is cast (CR 601.2a).
#[test]
fn leaving_a_graveyard_triggers_for_every_way_out() {
    let raise = sorcery(
        "Test Raise",
        "ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouOwn | TgtPrompt$ Text",
    );
    let banish = sorcery(
        "Test Banish",
        "ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | TgtPrompt$ Text",
    );
    let reanimate = sorcery(
        "Test Reanimate",
        "ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | TgtPrompt$ Text",
    );
    let mut sc = scenario(&[exodus(), raise, banish, reanimate, bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Exodus"]);
    sc.cards(P0, Zone::Graveyard, &["Test Grizzly"; 3]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Raise", "Test Banish", "Test Reanimate"],
    );
    let mut s = Script::new(sc.build());
    let g = graveyard(&s, P0, "Test Grizzly");
    s.cast("Test Raise").target_object(g[0]).pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Exodus"), 1, "to a hand");
    s.cast("Test Banish").target_object(g[1]).pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Exodus"), 2, "to exile");
    s.cast("Test Reanimate").target_object(g[2]).pay();
    settle(&mut s);
    assert_eq!(named(&s, "Test Grizzly").len(), 1);
    assert_eq!(triggered(&s, "Test Exodus"), 3, "onto the battlefield");
    // The sorceries themselves went to the graveyard and stayed there: no creature cards.
}

// CR 601.2a, 603.10a: casting a card from a graveyard moves it to the stack — it leaves the
// graveyard (no `Apply` batch moves it: detected where it moves, D-112).
#[test]
fn a_card_cast_from_a_graveyard_leaves_it() {
    let any_card = watcher(
        "Test Any Exodus",
        "ChangesZone | Origin$ Graveyard | Destination$ Any | ValidCard$ Card.YouOwn",
    );
    let echo = card(
        "Test Echo",
        "W",
        "Instant",
        "A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nK:Flashback:W",
    );
    let mut sc = scenario(&[any_card, echo]);
    sc.cards(P0, Zone::Battlefield, &["Test Any Exodus"]);
    sc.cards(P0, Zone::Graveyard, &["Test Echo"]);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast_with("Test Echo"), "flashback from the graveyard");
    s.cast_with("Test Echo").pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Any Exodus"), 1);
    assert!(
        s.st.zones
            .exile
            .iter()
            .any(|&id| chars(&s.st, id).name == "Test Echo"),
        "flashback exiles it (CR 702.34a)"
    );
}

// CR 603.2c with "one or more": the cards one instruction moves out of a graveyard are one
// event; "that many" is how many.
#[test]
fn one_or_more_cards_leaving_a_graveyard_is_one_event() {
    let tomb = card(
        "Test Tomb",
        "3",
        "Artifact",
        "T:Mode$ ChangesZoneAll | ValidCards$ Creature.YouOwn | Origin$ Graveyard | Destination$ Any | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggerCount$Amount",
    );
    let sweep = sorcery(
        "Test Sweep",
        "ChangeZoneAll | ChangeType$ Card.YouOwn | Origin$ Graveyard | Destination$ Exile",
    );
    let mut sc = scenario(&[tomb, sweep, bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Tomb"]);
    sc.cards(P0, Zone::Graveyard, &["Test Grizzly"; 3]);
    sc.cards(P0, Zone::Hand, &["Test Sweep"]);
    let mut s = Script::new(sc.build());
    let before = s.st.players[0].life;
    s.cast("Test Sweep").pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Tomb"), 1);
    assert_eq!(s.st.players[0].life, before + 3, "that many");
}

/// "Whenever another creature dies, or a creature card is put into a graveyard from
/// anywhere other than the battlefield, or a creature card leaves your graveyard, this
/// creature deals 1 damage to each opponent." — three trigger lines, one ability.
fn konrad() -> String {
    card(
        "Test Grim Knight",
        "3 B B",
        "Legendary Creature Human Knight",
        "PT:5/4\n\
         T:Mode$ ChangesZone | Origin$ Hand,Graveyard,Exile,Stack,Library,Command | Destination$ Graveyard | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ TrigDmg | TriggerDescription$ Whenever a creature card is put into a graveyard from anywhere other than the battlefield, …\n\
         T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ TrigDmg | Secondary$ True | TriggerDescription$ Text.\n\
         T:Mode$ ChangesZone | Origin$ Graveyard | Destination$ Any | ValidCard$ Card.Creature+Other+YouOwn | TriggerZones$ Battlefield | Execute$ TrigDmg | Secondary$ True | TriggerDescription$ Text.\n\
         SVar:TrigDmg:DB$ DealDamage | Defined$ Player.Opponent | NumDmg$ 1\n\
         A:AB$ Mill | Cost$ 1 | NumCards$ 1 | Defined$ Player | SpellDescription$ Text.",
    )
}

// CR 603.1b, 603.2c: one ability, three conditions; each event once.
#[test]
fn three_conditions_of_one_ability() {
    let kill = card(
        "Test Kill",
        "W",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | TgtPrompt$ Text | SpellDescription$ Text.",
    );
    let raise = sorcery(
        "Test Raise",
        "ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouOwn | TgtPrompt$ Text",
    );
    let mut sc = scenario(&[konrad(), kill, raise, bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grim Knight", "Test Grizzly"]);
    sc.cards(P0, Zone::Library, &["Test Grizzly"]);
    sc.cards(P1, Zone::Library, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Kill", "Test Raise"]);
    let mut s = Script::new(sc.build());
    let def =
        s.st.catalog
            .defs
            .iter()
            .find(|d| d.name == "Test Grim Knight")
            .unwrap()
            .clone();
    let triggers: Vec<_> = def
        .abilities
        .iter()
        .filter(|a| matches!(a, card_model::AbilityDef::Triggered { .. }))
        .collect();
    assert_eq!(triggers.len(), 1, "one ability");
    let life = |s: &Script| s.st.players[1].life;
    let start = life(&s);
    let g = named(&s, "Test Grizzly");
    s.cast("Test Kill").target_object(g[0]).pay();
    settle(&mut s);
    assert_eq!(life(&s), start - 1, "another creature died");
    // Each player mills a card: two creature cards put into graveyards from libraries.
    s.activate("Test Grim Knight").pay();
    settle(&mut s);
    assert_eq!(life(&s), start - 3, "two creature cards milled");
    let mine = graveyard(&s, P0, "Test Grizzly");
    s.cast("Test Raise").target_object(mine[0]).pay();
    settle(&mut s);
    assert_eq!(life(&s), start - 4, "a creature card left my graveyard");
    assert_eq!(triggered(&s, "Test Grim Knight"), 4);
}

// CR 603.6c: "returned to your hand from the battlefield" is a leaves-the-battlefield
// trigger for one destination: a bounce, not a death.
#[test]
fn leaving_the_battlefield_for_one_zone() {
    let homing = watcher(
        "Test Homing",
        "ChangesZone | Origin$ Battlefield | Destination$ Hand | ValidCard$ Creature.YouOwn",
    );
    let bounce = sorcery(
        "Test Bounce",
        "ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | TgtPrompt$ Text",
    );
    let kill = sorcery("Test Kill All", "DestroyAll | ValidCards$ Creature");
    let mut sc = scenario(&[homing, bounce, kill, bear()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Homing", "Test Grizzly", "Test Grizzly"],
    );
    sc.cards(P0, Zone::Hand, &["Test Bounce", "Test Kill All"]);
    let mut s = Script::new(sc.build());
    let g = named(&s, "Test Grizzly");
    s.cast("Test Bounce").target_object(g[0]).pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Homing"), 1);
    s.cast("Test Kill All").pay();
    settle(&mut s);
    assert_eq!(
        triggered(&s, "Test Homing"),
        1,
        "dying is no return to hand"
    );
}

// CR 400.2, 603.6: a card that left a graveyard for a hand is hidden there; what the
// trigger is about is not named to the opponent, and the card's new identity isn't either.
#[test]
fn an_opponent_sees_no_hidden_card_of_a_graveyard_trigger() {
    let raise = sorcery(
        "Test Raise",
        "ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouOwn | TgtPrompt$ Text",
    );
    let mut sc = scenario(&[exodus(), raise, bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Exodus"]);
    sc.cards(P0, Zone::Graveyard, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Raise"]);
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    let g = graveyard(&s, P0, "Test Grizzly");
    s.cast("Test Raise").target_object(g[0]).pay();
    // Resolve the sorcery; the trigger goes on the stack.
    for _ in 0..10 {
        if s.st
            .stack
            .iter()
            .any(|so| matches!(so.kind, engine_core::stack::StackKind::Ability { .. }))
        {
            break;
        }
        if s.decision().kind == engine_core::ChoiceKind::Priority {
            s.pass();
        } else {
            settle(&mut s);
        }
    }
    let in_hand = s.find(P0, Zone::Hand, "Test Grizzly").expect("returned");
    let view = engine_core::view::seat_view(&s.st, Seat::Player(P1));
    assert_eq!(view.stack.len(), 1, "the trigger");
    assert_eq!(
        view.stack[0].about, None,
        "about nothing the opponent can see"
    );
    let seen = EventView::new(&st0, Seat::Player(P1)).redact(&s.events);
    let named_new = seen
        .iter()
        .any(|e| format!("{e:?}").contains(&format!("ObjectId({})", in_hand.0)));
    assert!(
        !named_new,
        "the card in the hand is never named to the opponent"
    );
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Exodus"), 1);
}

// Shapes not built stay blocked by name.
#[test]
fn hidden_and_unsettled_shapes_are_blocked() {
    let blocked = |trigger: &str, blocker: &str| {
        let text = watcher("Test Blocked", trigger);
        let b = forge_test_blockers(&text);
        assert!(b.iter().any(|x| x == blocker), "{trigger}: {b:?}");
    };
    // Between hidden zones, nobody sees what the card is (CR 400.2).
    blocked(
        "ChangesZone | Origin$ Library | Destination$ Hand | ValidCard$ Creature.YouOwn",
        "trig:ChangesZone Library->Hand",
    );
    blocked(
        "ChangesZone | Origin$ Any | Destination$ Hand | ValidCard$ Card.YouOwn",
        "trig:ChangesZone Any->Hand",
    );
    // D-498. Require explicit entry wording to distinguish this from leaving.
    blocked(
        "ChangesZone | Origin$ Graveyard | Destination$ Battlefield | ValidCard$ Creature",
        "trig:ChangesZone Graveyard->Battlefield",
    );
    // Leaving exile (not in 603.10a's list; to a hand it would look back).
    blocked(
        "ChangesZone | Origin$ Exile | Destination$ Any | ValidCard$ Card",
        "trig:ChangesZone Exile->Any",
    );
    // "A creature" put into a graveyard from anywhere: a token there too, or only cards (CR
    // 111.1)? A script without `!token` is read as "card" only if the card says so.
    blocked(
        "ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Creature",
        "trig:ChangesZone tokens or cards",
    );
    // The card itself, going to a graveyard from anywhere: a trigger of the card there.
    blocked(
        "ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Card.Self",
        "trig:ChangesZone about this card off the battlefield",
    );
}

// CR 603.10: a look-back trigger uses the abilities that existed just before the event — a
// permanent put onto the battlefield from the graveyard by that event doesn't see cards leave
// the graveyard, itself or others. Once there, it does.
#[test]
fn what_arrives_with_the_event_does_not_look_back_at_it() {
    let crew = card(
        "Test Bone Crew",
        "3 B",
        "Creature Skeleton",
        "PT:3/3\n\
         T:Mode$ ChangesZoneAll | ValidCards$ Creature.YouOwn | Origin$ Graveyard | Destination$ Any | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
    );
    let rise = sorcery(
        "Test Rise",
        "ChangeZoneAll | ChangeType$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield",
    );
    let raise = sorcery(
        "Test Raise",
        "ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouOwn | TgtPrompt$ Text",
    );
    let kill = sorcery(
        "Test Kill",
        "Destroy | ValidTgts$ Creature | TgtPrompt$ Text",
    );
    let mut sc = scenario(&[crew, rise, raise, kill, bear()]);
    sc.cards(
        P0,
        Zone::Graveyard,
        &["Test Bone Crew", "Test Grizzly", "Test Grizzly"],
    );
    sc.cards(P0, Zone::Hand, &["Test Rise", "Test Kill", "Test Raise"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Rise").pay();
    settle(&mut s);
    assert_eq!(named(&s, "Test Bone Crew").len(), 1);
    assert_eq!(named(&s, "Test Grizzly").len(), 2);
    assert_eq!(triggered(&s, "Test Bone Crew"), 0, "it wasn't there before");
    let g = named(&s, "Test Grizzly");
    s.cast("Test Kill").target_object(g[0]).pay();
    settle(&mut s);
    let dead = graveyard(&s, P0, "Test Grizzly");
    s.cast("Test Raise").target_object(dead[0]).pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Bone Crew"), 1, "now it was there");
}

// D-498. CR 603.6a. "Enters from" is checked after the move, even when
// an old-object trigger looks back at the very same event.
#[test]
fn the_returning_creature_sees_itself_and_the_departure_watcher_sees_the_old_card() {
    let creature = card(
        "Test Homing Bird",
        "W",
        "Creature Bird",
        "PT:2/2\n\
        T:Mode$ ChangesZone | Origin$ Graveyard | Destination$ Battlefield | TriggerZones$ Battlefield | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ When CARDNAME enters from a graveyard, you gain 2 life.\n\
        SVar:Heal:DB$ GainLife | LifeAmount$ 2",
    );
    let watcher = card(
        "Test Bird Watch",
        "W",
        "Enchantment",
        "T:Mode$ ChangesZone | Origin$ Graveyard | Destination$ Battlefield | TriggerZones$ Battlefield | ValidCard$ Creature.YouOwn | Execute$ Boost | TriggerDescription$ Whenever a creature enters from your graveyard, put a +1/+1 counter on it.\n\
        SVar:Boost:DB$ PutCounter | Defined$ TriggeredCard | CounterType$ P1P1 | CounterNum$ 1",
    );
    let raise = sorcery(
        "Test Wing Recall",
        "ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | TgtPrompt$ Text",
    );
    let hush = card(
        "Test Still Air",
        "W",
        "Artifact",
        "S:Mode$ DisableTriggers | ValidCause$ Creature | ValidMode$ ChangesZone,ChangesZoneAll | Destination$ Battlefield | Description$ Text.",
    );
    for suppressed in [false, true] {
        let mut sc = scenario(&[
            creature.clone(),
            watcher.clone(),
            exodus(),
            raise.clone(),
            hush.clone(),
        ]);
        sc.cards(P0, Zone::Battlefield, &["Test Bird Watch", "Test Exodus"]);
        if suppressed {
            sc.card(P0, Zone::Battlefield, "Test Still Air");
        }
        sc.cards(P0, Zone::Hand, &["Test Homing Bird", "Test Wing Recall"]);
        let old = sc.card(P0, Zone::Graveyard, "Test Homing Bird");
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(old)).join(" ");
        assert!(text.contains("enters from a graveyard"), "{text}");
        s.cast("Test Homing Bird").pay();
        settle(&mut s);
        assert_eq!(triggered(&s, "Test Homing Bird"), 0);
        assert_eq!(triggered(&s, "Test Bird Watch"), 0);
        s.cast("Test Wing Recall").target_object(old).pay();
        settle(&mut s);
        // D-1186. Both triggers share the same prohibited cause,
        // even though this watcher looks back at the old card.
        assert_eq!(triggered(&s, "Test Exodus"), usize::from(!suppressed));
        assert_eq!(triggered(&s, "Test Homing Bird"), usize::from(!suppressed));
        assert_eq!(triggered(&s, "Test Bird Watch"), usize::from(!suppressed));
        let birds = named(&s, "Test Homing Bird");
        assert_eq!(birds.len(), 2);
        assert_eq!(
            birds
                .iter()
                .filter(|&&id| chars(&s.st, id).power == Some(3))
                .count(),
            usize::from(!suppressed)
        );
    }
}
