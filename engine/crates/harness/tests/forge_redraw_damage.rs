//! D-1239. See docs/rules-notes/d1239-redraw-damage.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    events::DamageTarget,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Singing Smoke";
const RENEW: &str = r#"Name:Test Singing Smoke
ManaCost:0
Types:Sorcery
A:SP$ Discard | Defined$ Player | Mode$ Hand | Optional$ True | RememberDiscardingPlayers$ True | SubAbility$ Take | SpellDescription$ Text.
SVar:Take:DB$ Draw | Defined$ Remembered | NumCards$ 2 | SubAbility$ Hurt
SVar:Hurt:DB$ DamageAll | ValidPlayers$ Opponent.IsRemembered | NumDmg$ 3 | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
K:Flashback:0
Oracle:Text."#;
const LIMIT: &str = "Name:Test Singing Shield\nManaCost:1\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
const ASH: &str = "Name:Test Singing Ash\nManaCost:2\nTypes:Artifact\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Avoid | Description$ Text.\nSVar:Avoid:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile | Hidden$ True\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[RENEW, LIMIT, ASH], &[]),
        1239,
    );
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Island");
    sc.card(B, Hand, NAME);
    sc
}
fn answer(s: &mut Script, p: PlayerId, yes: bool) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, p));
    s.pick("renew", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn the_empty_hand_and_the_replaced_discard_both_count_only_after_every_draw() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Singing Ash");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(B, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("draw two cards") && text.contains("3 damage to each opponent"),
        "{text}"
    );
    s.cast(NAME).pay();
    let spell = s.st.stack.last().unwrap().id;
    s.pass_all();
    answer(&mut s, B, true);
    answer(&mut s, C, true);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Discarded { .. } | Event::Drew { .. } | Event::DamageDealt { .. }
        )),
        0
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        answer(game, A, true);
        let mut draws = Vec::new();
        let mut hit = Vec::new();
        for e in &game.events {
            match e {
                Event::Drew { player, .. } => draws.push(*player),
                Event::DamageDealt {
                    target: DamageTarget::Player(p),
                    amount,
                    combat,
                    source,
                } => {
                    assert_eq!(draws, [B, B, C, C, A, A]);
                    assert_eq!((*source, *amount, *combat), (spell, 3, false));
                    hit.push(*p)
                }
                _ => {}
            }
        }
        hit.sort();
        assert_eq!(hit, [A, C]);
        assert!(game.find(A, Exile, "Island").is_some());
        assert_eq!(game.count(|e| matches!(e, Event::Discarded { .. })), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn only_accepting_opponents_are_hit_and_a_flashback_has_its_own_choices() {
    let mut s = Script::new(scene().build());
    s.cast(NAME).pay().pass_all();
    answer(&mut s, B, false);
    answer(&mut s, C, true);
    answer(&mut s, A, false);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::DamageDealt {
                target: DamageTarget::Player(C),
                ..
            }
        )),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 1);
    assert!(s.find(A, Hand, "Island").is_some());
    assert!(s.find(B, Graveyard, NAME).is_some());
    s.cast_with(NAME).pay().pass_all();
    answer(&mut s, B, true);
    answer(&mut s, C, false);
    answer(&mut s, A, true);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::DamageDealt {
                target: DamageTarget::Player(A),
                ..
            }
        )),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 2);
    assert!(s.find(B, Exile, NAME).is_some());
}
#[test]
fn prohibited_draws_never_join_the_group() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Singing Shield");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    answer(&mut s, B, true);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 2);
}
#[test]
fn reject_unbound_damage_and_changed_draw_instructions() {
    for bad in [
        RENEW.replace("Opponent.IsRemembered", "Opponent"),
        RENEW.replace("Opponent.IsRemembered", "Player.IsRemembered"),
        RENEW.replace("NumDmg$ 3", "NumDmg$ 0"),
        RENEW.replace("NumDmg$ 3", "NumDmg$ 2 | ValidCards$ Creature"),
        RENEW.replace("Defined$ Remembered", "Defined$ You"),
        RENEW.replace(
            "RememberDiscardingPlayers$ True",
            "RememberDiscardingPlayers$ False",
        ),
        RENEW.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
