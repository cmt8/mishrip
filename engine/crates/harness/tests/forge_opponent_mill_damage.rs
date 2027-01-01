//! D-592. See docs/rules-notes/d592-opponent-mill-damage.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Ash Owl";
const CHOICE: &str = "Name:Test Ash Owl\nManaCost:0\nTypes:Creature Bird\nPT:2/3\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Offer | TriggerDescription$ Text.\n\
 SVar:Offer:DB$ GenericChoice | ValidTgts$ Opponent | Choices$ Permit,Refuse\n\
 SVar:Permit:DB$ Draw | Defined$ You | NumCards$ 3 | SpellDescription$ Text.\n\
 SVar:Refuse:DB$ Mill | Defined$ You | NumCards$ 3 | RememberMilled$ True | SubAbility$ Hurt | SpellDescription$ Text.\n\
 SVar:Hurt:DB$ DealDamage | Defined$ ParentTarget | NumDmg$ X | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:X:Remembered$CardManaCost\n\
 Oracle:When Test Ash Owl enters, target opponent may have you draw three cards. If the player doesn't, you mill three cards, then Test Ash Owl deals damage to that player equal to the total mana value of those cards.";
const SMALL: &str = "Name:Test Ash Lamp\nManaCost:2\nTypes:Artifact\nOracle:";
const LARGE: &str = "Name:Test Ash Tree\nManaCost:3 G\nTypes:Creature Treefolk\nPT:2/6\nOracle:";
const KILL: &str = "Name:Test Ash Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test White Cover\nManaCost:0\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Player | Description$ Text.\nOracle:Text.";
const ASH: &str = "Name:Test White Ash\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
 SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CHOICE, SMALL, LARGE, KILL, STOP, ASH], &[]),
        592,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Library, cards);
    sc.card(A, Hand, NAME);
    sc.card(A, Graveyard, "Test Ash Tree");
    sc.card(B, Hand, "Test Ash Storm");
    for p in [B, C] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn offer(sc: Scenario, kill: bool) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("target opponent") && text.contains("total mana value"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all().target_player(C);
    if kill {
        let id = s.find(A, Battlefield, NAME).unwrap();
        s.pass().cast("Test Ash Storm").target_object(id).pass_all();
    }
    s.pass_all();
    assert_eq!(s.who(), C);
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    assert!(player_view(&s.st, B).decision.is_none());
    s
}
fn choose(s: &mut Script, i: u8) {
    s.pick(
        "instruction",
        |_, o| matches!(o,OptionDesc::Instruction{index,..} if *index==i),
    )
    .keep_graveyard_order();
}
#[test]
fn the_opponent_may_allow_drawing_instead() {
    let mut s = offer(scene(&["Forest", "Test Ash Tree", "Test Ash Lamp"]), false);
    choose(&mut s, 0);
    assert_eq!(s.st.player(A).drawn_this_turn, 3);
    assert_eq!(s.st.player(C).life, 40);
    assert_eq!(s.st.zones.graveyards[0].len(), 1);
}
#[test]
fn the_milled_cards_count_once_even_after_source_departure_or_replacement() {
    for ash in [false, true] {
        let mut sc = scene(&["Test Ash Tree", "Test Ash Lamp", "Forest", "Test Ash Tree"]);
        if ash {
            sc.card(B, Battlefield, "Test White Ash");
        }
        let mut s = offer(sc, true);
        let n = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            choose(g, 1);
            assert_eq!(g.st.player(A).drawn_this_turn, 0);
            assert_eq!(g.st.player(B).life, 40);
            assert_eq!(g.st.player(C).life, 34);
            assert!(
                g.find(A, if ash { Exile } else { Graveyard }, "Test Ash Lamp")
                    .is_some()
            );
            assert_eq!(
                g.count(|e| matches!(e, Event::DamageDealt { amount: 6, .. })),
                1
            );
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn mandatory_mill_can_take_only_one_and_a_prohibited_draw_is_unavailable() {
    let mut sc = scene(&["Test Ash Lamp"]);
    sc.card(C, Battlefield, "Test White Cover");
    let mut s = offer(sc, false);
    assert_eq!(s.options().len(), 1);
    choose(&mut s, 1);
    assert_eq!(s.st.player(C).life, 38);
    assert!(!s.st.is_over());
}
#[test]
fn reject_unrelated_memory_and_damage_references() {
    for bad in [
        CHOICE.replace("ParentTarget", "You"),
        CHOICE.replace("RememberMilled$ True", "RememberMilled$ False"),
        CHOICE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        CHOICE.replace("Remembered$CardManaCost", "Remembered$CardPower"),
        CHOICE.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
