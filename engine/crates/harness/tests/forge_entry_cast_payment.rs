//! D-1134. See docs/rules-notes/d1134-entry-cast-payment.md.
use card_model::{Color, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cave Guide";
const GROUP: &str = "Name:Test Cave Guide\nManaCost:1 G\nTypes:Creature Elf\nPT:2/2\n\
T:Mode$ ChangesZoneAll | Origin$ Any | Destination$ Battlefield | ValidCards$ Creature.YouCtrl+!token+!wasCast,Creature.YouCtrl+!token+CastSa Spell.ManaSpent EQ0 | TriggerZones$ Battlefield | Execute$ Learn | TriggerDescription$ Whenever CARDNAME and/or one or more other nontoken creatures you control enter, if none of them were cast or no mana was spent to cast them, draw a card.\n\
SVar:Learn:DB$ Draw | Defined$ You | NumCards$ 1\nOracle:Whenever Test Cave Guide and/or one or more other nontoken creatures you control enter, if none of them were cast or no mana was spent to cast them, draw a card.";
const COPY: &str = "Name:Test Cave Guide\nManaCost:2 U\nTypes:Creature Elf\nPT:1/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other+!token+!wasCast+YouCtrl | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ CopyPermanent | Defined$ TriggeredCardLKICopy | SetColor$ White | SetCreatureTypes$ Illusion | SetPower$ 0 | SetToughness$ 1\nOracle:Whenever another nontoken creature you control enters, if it wasn't cast, create a token that's a copy of that creature except it's a 0/1 white Illusion.";
const CUB: &str =
    "Name:Test Loud Cub\nManaCost:G\nTypes:Creature Bear\nPT:2/1\nK:Trample\nOracle:Trample";
const FREE: &str = "Name:Test Quiet Cub\nManaCost:0\nTypes:Creature Bear\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test Dismiss\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Springtime\nManaCost:1\nTypes:Sorcery\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Test Nest\nManaCost:0\nTypes:Sorcery\nA:SP$ Token | TokenScript$ test_rat | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const CLONE: &str = "Name:Test Shadow\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[watch, CUB, FREE, KILL, RETURN, TOKEN, CLONE],
            &[(
                "test_rat",
                "Name:Test Rat\nManaCost:no cost\nColors:black\nTypes:Creature Rat\nPT:1/1\nOracle:",
            )],
        ),
        1134,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest", "Forest"]);
    sc
}
#[test]
fn free_spells_are_cast_and_only_the_zero_mana_group_qualifies() {
    for (watch, draw) in [(GROUP, true), (COPY, false)] {
        let mut sc = scene(watch);
        let guide = sc.card(A, Battlefield, NAME);
        sc.cards(A, Hand, &["Test Loud Cub", "Test Quiet Cub", "Test Nest"]);
        let mut g = Script::new(sc.build());
        let text = rules_text(g.st.card_def(guide)).join(" ");
        assert!(
            text.contains(if draw {
                "no mana was spent to cast them"
            } else {
                "if it wasn't cast"
            }),
            "{text}"
        );
        g.cast("Test Loud Cub").pay().pass_all();
        assert!(g.st.stack.is_empty());
        g.cast("Test Nest").pass_all();
        assert!(g.st.stack.is_empty());
        g.cast("Test Quiet Cub").pass_all();
        assert_eq!(g.st.stack.len(), usize::from(draw));
        if draw {
            g.pass_all();
        }
        assert_eq!(g.st.zones.hands[0].len(), usize::from(draw));
    }
}
#[test]
fn one_trigger_for_the_whole_group_including_the_source_itself() {
    for others in [false, true] {
        let mut sc = scene(GROUP);
        sc.card(A, Graveyard, NAME);
        if others {
            sc.cards(A, Graveyard, &["Test Loud Cub", "Test Quiet Cub"]);
        }
        sc.card(A, Hand, "Test Springtime");
        let mut g = Script::new(sc.build());
        g.cast("Test Springtime").pay().pass_all();
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].facts.amount, if others { 3 } else { 1 });
        g.pass_all();
        assert_eq!(g.st.zones.hands[0].len(), 1);
    }
}
#[test]
fn only_another_uncast_creature_is_copied_even_after_it_leaves() {
    let mut sc = scene(COPY);
    sc.cards(A, Graveyard, &[NAME, "Test Loud Cub"]);
    sc.cards(A, Hand, &["Test Springtime", "Test Dismiss"]);
    let mut g = Script::new(sc.build());
    g.cast("Test Springtime").pay().pass_all();
    assert_eq!(g.st.stack.len(), 1);
    let id = g.find(A, Battlefield, "Test Loud Cub").unwrap();
    g.cast("Test Dismiss").target_object(id).pass_all();
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    let n = g.events.len();
    for s in [&mut g, &mut saved] {
        s.pass_all();
        assert!(s.st.stack.is_empty());
        let token = s.find(A, Battlefield, "Test Loud Cub").unwrap();
        assert!(s.st.object(token).is_token);
        let c = chars(&s.st, token);
        assert_eq!((c.power, c.toughness), (Some(0), Some(1)));
        assert_eq!(c.colors, [Color::White]);
        assert_eq!(c.subtypes, ["Illusion"]);
        assert!(c.keywords.contains(&Keyword::Trample));
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
    assert_eq!(&g.events[n..], saved.events);
}
#[test]
fn a_token_copy_can_see_its_own_entry_only_when_the_source_is_explicit() {
    for explicit in [true, false] {
        let plain = GROUP
            .replace("CARDNAME and/or one or more other", "one or more")
            .replace("Test Cave Guide and/or one or more other", "one or more");
        let mut sc = scene(if explicit { GROUP } else { &plain });
        let id = sc.card(A, Battlefield, NAME);
        sc.card(A, Hand, "Test Shadow");
        let mut g = Script::new(sc.build());
        g.cast("Test Shadow").target_object(id).pass_all();
        assert_eq!(g.st.stack.len(), usize::from(explicit));
        if explicit {
            g.pass_all();
            assert_eq!(g.st.zones.hands[0].len(), 1);
        }
    }
}

#[test]
fn other_payment_filters_and_ambiguous_entry_references_stay_blocked() {
    for bad in [
        GROUP.replace("ManaSpent EQ0", "ManaSpent EQ1"),
        GROUP.replace("if none", "if some"),
        GROUP.replace(
            "and/or one or more other nontoken creatures",
            "or another nontoken creature",
        ),
        GROUP.replace("Origin$ Any", "Origin$ Hand"),
        GROUP.replace(
            "ValidCards$ Creature.YouCtrl",
            "ValidCards$ Creature.OppCtrl",
        ),
        COPY.replace("!wasCast", "!wasCastByOpponent"),
        COPY.replace("TriggeredCardLKICopy", "TriggeredSourceLKICopy"),
        COPY.replace("Origin$ Any", "Origin$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
